use bevy_app::{App, AppExit, Last, Plugin, PluginsState, TaskPoolOptions, TaskPoolPlugin, TaskPoolThreadAssignmentPolicy};
use bevy_ecs::prelude::World;
use chorus_core::config::ServerConfig;
use chorus_core::schedule::{Scheduler, TickClock, run_tasks};
use std::time::{Duration, Instant};

const EMBEDDED_TASK_BUDGET: Duration = Duration::from_millis(10);
const POOLS_WITH_THEIR_OWN_THREAD: usize = 3;
const IO_MAX_THREADS: usize = 2;
const IO_SHARE: f32 = 0.1;
const ASYNC_COMPUTE_SHARE: f32 = 0.75;

/// Who drives the app and the [`Scheduler`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunMode {
    /// The server loop: runs the tick at its rate and the scheduler tasks in the time between ticks.
    #[default]
    Loop,
    /// A host calls `App::update`; each update runs the scheduler tasks for a short budget.
    Embedded,
    /// Nothing drives the app or the scheduler; for tests that call `App::update` and `run_tasks` themselves.
    Manual,
}

/// Sets the app runner for the chosen [`RunMode`].
#[derive(Clone, Copy, Debug, Default)]
pub struct RunnerPlugin {
    pub mode: RunMode,
}

impl Plugin for RunnerPlugin {
    fn build(&self, app: &mut App) {
        match self.mode {
            RunMode::Loop => {
                app.set_runner(run_loop);
            }
            RunMode::Embedded => {
                app.add_systems(Last, drive_scheduler);
            }
            RunMode::Manual => {}
        }
    }
}

fn run_loop(mut app: App) -> AppExit {
    if app.plugins_state() != PluginsState::Cleaned {
        while app.plugins_state() == PluginsState::Adding {
            bevy_tasks::tick_global_task_pools_on_main_thread();
        }
        app.finish();
        app.cleanup();
    }

    loop {
        app.update();

        if let Some(exit) = app.should_exit() {
            return exit;
        }

        let gap_started = Instant::now();
        let deadline = gap_started + app.world().resource::<TickClock>().remaining();
        let mut slept = Duration::ZERO;
        loop {
            run_tasks(app.world_mut(), deadline);
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            match app.world_mut().resource_mut::<Scheduler>().next_wake() {
                Some(wake) if wake < deadline => std::thread::sleep(wake.saturating_duration_since(now)),
                _ => spin_sleep::sleep(deadline.saturating_duration_since(now)),
            }
            slept += now.elapsed();
        }
        app.world_mut().resource_mut::<Scheduler>().record_gap(gap_started.elapsed(), slept);
    }
}

fn drive_scheduler(world: &mut World) {
    run_tasks(world, Instant::now() + EMBEDDED_TASK_BUDGET);
}

/// Sizes the Bevy task pools from `[server] threads`. Skipped when the app already has a `TaskPoolPlugin`.
pub struct TaskPoolsPlugin;

impl Plugin for TaskPoolsPlugin {
    fn build(&self, app: &mut App) {
        if app.is_plugin_added::<TaskPoolPlugin>() {
            return;
        }
        let threads = app.world().resource::<ServerConfig>().threads.count();
        let every_pool_gets_one = threads >= POOLS_WITH_THEIR_OWN_THREAD;
        let min_threads = usize::from(every_pool_gets_one);
        let async_limit = if every_pool_gets_one { threads - (POOLS_WITH_THEIR_OWN_THREAD - 1) } else { usize::MAX };
        app.add_plugins(TaskPoolPlugin {
            task_pool_options: TaskPoolOptions {
                min_total_threads: threads,
                max_total_threads: threads,
                io: thread_policy(min_threads, IO_MAX_THREADS, IO_SHARE),
                async_compute: thread_policy(min_threads, async_limit, ASYNC_COMPUTE_SHARE),
                compute: thread_policy(min_threads, usize::MAX, 1.0),
            },
        });
    }
}

fn thread_policy(min_threads: usize, max_threads: usize, percent: f32) -> TaskPoolThreadAssignmentPolicy {
    TaskPoolThreadAssignmentPolicy {
        min_threads,
        max_threads,
        percent,
        on_thread_spawn: None,
        on_thread_destroy: None,
    }
}
