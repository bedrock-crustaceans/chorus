use bevy_ecs::message::{Message, MessageMutator, MessageWriter};
use bevy_ecs::system::SystemParam;

pub trait Request: Message {
    type Cancel: Message;
    fn cancel(&self, reason: Option<String>) -> Self::Cancel;
}

#[derive(SystemParam)]
pub struct Requests<'w, 's, T: Request> {
    requests: MessageMutator<'w, 's, T>,
    cancels: MessageWriter<'w, <T as Request>::Cancel>,
}

impl<T: Request> Requests<'_, '_, T> {
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.requests.read()
    }

    pub fn cancel(&mut self, request: &T, reason: Option<String>) {
        self.cancels.write(request.cancel(reason));
    }

    pub fn for_each(&mut self, mut review: impl FnMut(&mut T) -> Option<Option<String>>) {
        for request in self.requests.read() {
            if let Some(reason) = review(request) {
                self.cancels.write(request.cancel(reason));
            }
        }
    }
}

macro_rules! attempt {
    ($attempt:ty) => {
        impl $attempt {
            pub fn cancel(&mut self) {
                self.cancelled.get_or_insert(None);
            }

            pub fn cancel_with(&mut self, reason: impl Into<String>) {
                if !matches!(self.cancelled, Some(Some(_))) {
                    self.cancelled = Some(Some(reason.into()));
                }
            }

            pub fn is_cancelled(&self) -> bool {
                self.cancelled.is_some()
            }
        }
    };
}

pub(crate) use attempt;
