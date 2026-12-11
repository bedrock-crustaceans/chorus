use crate::bedrock::overworld::surface::info_noise;
use crate::shared::rng::mersenne::MersenneTwister;
use molang::catalog::{QueryAdmission, QuerySetMask, Side};
use molang::compile::{CompileFailure, CompileOptions, CompileOutcome, Expr, compile};
use molang::diag::DiagCode;
use molang::rng::unit_32;
use molang::stdlib::{self, query};
use molang::version::MolangVersion;
use molang::vm::{EvalCx, Host as MolangHost, HostAccess, NoArrays, NoContext, NullSink, QueryCx, QueryResult, QueryTable, Subjects, Value, VariableMap, VariableName};
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Clone, Copy, Default)]
pub struct Variables {
    pub origin: [f32; 3],
    pub world: [f32; 3],
}

pub trait Host {
    fn heightmap(&mut self, x: i32, z: i32) -> i32;
    fn above_top_solid(&mut self, x: i32, z: i32) -> i32;
}

struct ScatterHost;

impl MolangHost for ScatterHost {
    type ActorRef = ();
    type ItemRef = ();
    type BlockRef = ();
    type Access<'w> = dyn Host + 'w;
}

impl HostAccess<ScatterHost> for dyn Host + '_ {
    fn resolve_actor(&self, _from: &Subjects<ScatterHost>, _actor: ()) -> Option<()> {
        None
    }
}

static QUERIES: LazyLock<QueryTable<ScatterHost>> = LazyLock::new(|| {
    let mut table = QueryTable::new(stdlib::queries(Side::Server));
    table
        .set(query::HEIGHTMAP, |cx: &mut QueryCx<'_, '_, ScatterHost>| -> QueryResult<ScatterHost> {
            let x = cx.arg_f32(0).unwrap_or(0.0).round() as i32;
            let z = cx.arg_f32(1).unwrap_or(0.0).round() as i32;
            Ok(Value::Float(cx.host().heightmap(x, z) as f32))
        })
        .expect("query.heightmap is in the catalogue");
    table
        .set(query::ABOVE_TOP_SOLID, |cx: &mut QueryCx<'_, '_, ScatterHost>| -> QueryResult<ScatterHost> {
            let x = cx.arg_f32(0).unwrap_or(0.0).round() as i32;
            let z = cx.arg_f32(1).unwrap_or(0.0).round() as i32;
            Ok(Value::Float(cx.host().above_top_solid(x, z) as f32))
        })
        .expect("query.above_top_solid is in the catalogue");
    table
        .set(query::NOISE, |cx: &mut QueryCx<'_, '_, ScatterHost>| -> QueryResult<ScatterHost> {
            let x = cx.arg_f32(0).unwrap_or(0.0);
            let z = cx.arg_f32(1).unwrap_or(0.0);
            Ok(Value::Float(info_noise(x, z)))
        })
        .expect("query.noise is in the catalogue");
    table
});

static OPTIONS: LazyLock<CompileOptions> = LazyLock::new(|| {
    CompileOptions::server(MolangVersion::LATEST)
        .with_admission(QueryAdmission::Sets(QuerySetMask::DEFAULT | QuerySetMask::WORLD_GEN))
});

#[derive(Debug)]
pub enum Expression {
    Number(f32),
    Unsupported(String),
    Compiled(CompiledExpression),
}

#[derive(Debug)]
pub struct CompiledExpression {
    expr: Option<Expr>,
    unsupported: Option<String>,
}

impl Expression {
    pub fn parse(text: &str) -> Self {
        let compiled = compile(text, &OPTIONS);
        let mut unsupported = match compiled.outcome() {
            CompileOutcome::Success(_) => None,
            CompileOutcome::Rejected(_) => compiled.errors().next().map(|diagnostic| {
                if diagnostic.code() == DiagCode::UnknownQuery {
                    let span = diagnostic.span();
                    text.get(span.start as usize..span.end as usize).unwrap_or(text).to_owned()
                } else {
                    diagnostic.message().into_owned()
                }
            }),
            _ => Some(format!("{:?}", compiled.failure().unwrap_or(CompileFailure::Rejected))),
        };
        let expr = compiled.expr_or_zero().cloned();
        if unsupported.is_none() {
            unsupported = expr.as_ref().and_then(|expr| expr.queries().find(|name| QUERIES.is_stub(name).unwrap_or(false))).map(str::to_owned);
        }
        Self::Compiled(CompiledExpression { expr, unsupported })
    }

    pub fn uses_random(&self) -> bool {
        match self {
            Self::Number(_) | Self::Unsupported(_) => false,
            Self::Compiled(compiled) => compiled.expr.as_ref().is_some_and(|expr| expr.has_side_effects(true)),
        }
    }

    pub fn constant(&self) -> Option<f32> {
        match self {
            Self::Number(value) => Some(*value),
            Self::Unsupported(_) | Self::Compiled(_) => None,
        }
    }

    pub fn collect_unsupported(&self, into: &mut BTreeMap<String, usize>) {
        match self {
            Self::Number(_) => {}
            Self::Unsupported(name) => *into.entry(name.clone()).or_default() += 1,
            Self::Compiled(compiled) => {
                if let Some(name) = &compiled.unsupported {
                    *into.entry(name.clone()).or_default() += 1;
                }
            }
        }
    }

    pub fn evaluate(&self, variables: &Variables, host: &mut dyn Host, random: &mut MersenneTwister) -> f32 {
        match self {
            Self::Number(value) => *value,
            Self::Unsupported(_) => 0.0,
            Self::Compiled(compiled) => compiled.evaluate(variables, host, random),
        }
    }
}

const WORLDX: VariableName = VariableName::new("worldx");
const WORLDY: VariableName = VariableName::new("worldy");
const WORLDZ: VariableName = VariableName::new("worldz");
const ORIGINX: VariableName = VariableName::new("originx");
const ORIGINY: VariableName = VariableName::new("originy");
const ORIGINZ: VariableName = VariableName::new("originz");
const IS_LEGACY: VariableName = VariableName::new("is_legacy");

impl CompiledExpression {
    fn evaluate(&self, variables: &Variables, host: &mut dyn Host, random: &mut MersenneTwister) -> f32 {
        let Some(expr) = &self.expr else { return 0.0 };
        let mut bindings = VariableMap::<ScatterHost>::new();
        bindings.set(WORLDX, Value::Float(variables.world[0]));
        bindings.set(WORLDY, Value::Float(variables.world[1]));
        bindings.set(WORLDZ, Value::Float(variables.world[2]));
        bindings.set(ORIGINX, Value::Float(variables.origin[0]));
        bindings.set(ORIGINY, Value::Float(variables.origin[1]));
        bindings.set(ORIGINZ, Value::Float(variables.origin[2]));
        bindings.set(IS_LEGACY, Value::Float(0.0));
        let mut rng = || unit_32(random.next_u32());
        let mut sink = NullSink;
        let context = NoContext;
        let arrays = NoArrays;
        let mut cx = EvalCx::new(host, &mut bindings, &context, &arrays, &mut rng, &mut sink).with_queries(&QUERIES);
        expr.eval_f32(&mut cx)
    }
}


