//! What a plugin's program costs: to start, to compile and to have.

use std::error::Error;
use std::time::{Duration, Instant};

use serde_json::json;
use serde_json::value::to_raw_value;
use wasm_encoder::{
    BlockType, CodeSection, ExportKind, ExportSection, Function, FunctionSection, Module, TypeSection, ValType,
};

use crate::parent::{Plugin, VISITOR};
use crate::walls;
use crate::wire::{FromPlugin, Settings, Start};

const LONG: Duration = Duration::from_secs(60);

fn usual() -> Start {
    Start {
        walls: walls(),
        no_new_code: true,
        engine: Settings::default(),
        ..Start::default()
    }
}

fn compiled(wasm: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let (plugin, _, compiled) = Plugin::start(
        &Start {
            give_compiled: true,
            ..usual()
        },
        wasm,
        LONG,
    )?;
    plugin.end(true)?;
    Ok(compiled)
}

pub fn start(small: &[u8], large: &[u8]) -> Result<(), Box<dyn Error>> {
    println!(
        "From starting the program until it's ready for calls, and the part of it that is compiling or loading.\n"
    );
    println!("| Plugin | | wasm | compiled | Ready, median | Ready, longest | Compiling or loading, median | Times |");
    println!("| --- | --- | --- | --- | --- | --- | --- | --- |");
    for (name, wasm) in [("small", small), ("large", large)] {
        let cached = compiled(wasm)?;
        let mut ways = vec![
            ("compiled", wasm, false, false),
            ("from a cache", &cached[..], true, false),
        ];
        if cfg!(feature = "parallel") {
            ways.insert(1, ("compiled on all processors", wasm, false, true));
        }
        for (way, bytes, is_compiled, parallel) in ways {
            let mut start = Start { is_compiled, ..usual() };
            start.engine.parallel = parallel;
            if parallel {
                // Its threads come later than the walls.
                start.walls.clear();
                start.no_new_code = false;
            }
            let (mut all, mut parts) = (Vec::new(), Vec::new());
            let begun = Instant::now();
            while all.len() < 40 && begun.elapsed() < Duration::from_secs(12) {
                let begun = Instant::now();
                let (plugin, part, _) = Plugin::start(&start, bytes, LONG)?;
                all.push(begun.elapsed());
                parts.push(part);
                plugin.end(true)?;
            }
            all.sort_unstable();
            parts.sort_unstable();
            println!(
                "| {name} | {way} | {} kB | {} kB | {:.1} ms | {:.1} ms | {:.1} ms | {} |",
                wasm.len() / 1000,
                cached.len() / 1000,
                milliseconds(all[all.len() / 2]),
                milliseconds(all[all.len() - 1]),
                milliseconds(parts[parts.len() / 2]),
                all.len()
            );
        }
    }
    Ok(())
}

fn milliseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

pub fn memory(small: &[u8], large: &[u8]) -> Result<(), Box<dyn Error>> {
    println!(
        "In MB (1,000,000 bytes). Own: what only this program has. Share: with its part of what is shared. All: RSS.\n"
    );
    println!("| Plugin | | Step | Own | Share | All |");
    println!("| --- | --- | --- | --- | --- | --- |");
    for (name, wasm) in [("small", small), ("large", large)] {
        let cached = compiled(wasm)?;
        for (way, bytes, is_compiled) in [("compiled", wasm, false), ("from a cache", &cached[..], true)] {
            let start = Start {
                is_compiled,
                in_steps: true,
                ..usual()
            };
            let mut plugin = Plugin::begin(&start, bytes, LONG)?;
            let input = to_raw_value(&json!({ "title": "A walk in the woods..." }))?;
            let mut called = false;
            loop {
                match plugin.hear()? {
                    FromPlugin::Step { name: step, memory, .. } => {
                        let mb = |bytes: u64| bytes as f64 / 1e6;
                        println!(
                            "| {name} | {way} | {step} | {:.1} | {} | {:.1} |",
                            mb(memory.own),
                            if memory.share == 0 {
                                "not known".to_owned()
                            } else {
                                format!("{:.1}", mb(memory.share))
                            },
                            mb(memory.all)
                        );
                        let wants_plugin = step == "engine and walls";
                        plugin.go()?;
                        if wants_plugin {
                            plugin.send(bytes)?;
                        }
                        if called {
                            break;
                        }
                    }
                    FromPlugin::Ready { .. } => {
                        for _ in 0..1000 {
                            plugin.call("title", &input, VISITOR, |_| json!(null))??;
                        }
                        called = true;
                        plugin.go()?;
                    }
                    other => return Err(format!("{other:?}").into()),
                }
            }
            plugin.end(true)?;
        }
    }
    Ok(())
}

/// No program gets more than this here. Others use this computer too.
const MOST: u64 = 2_000_000_000;

/// What makes the compiler slow: not how much code there is, but how it's put together.
pub fn compile(large: &[u8]) -> Result<(), Box<dyn Error>> {
    let (mut longest, mut most, mut worst, mut count) = (0, 0, 0, 0);
    for part in wasmparser::Parser::new(0).parse_all(large) {
        if let wasmparser::Payload::CodeSectionEntry(body) = part? {
            let variables: u64 = body
                .get_locals_reader()?
                .into_iter()
                .flatten()
                .map(|(count, _)| u64::from(count))
                .sum();
            let mut branches = 0;
            for step in body.get_operators_reader()? {
                use wasmparser::Operator::{Block, BrIf, BrTable, Else, If, Loop};
                branches += u64::from(matches!(
                    step?,
                    Block { .. } | Loop { .. } | If { .. } | Else | BrIf { .. } | BrTable { .. }
                ));
            }
            count += 1;
            longest = longest.max(body.range().len());
            most = most.max(variables);
            worst = worst.max(variables * branches);
        }
    }
    println!(
        "The large honest plugin has {count} functions. The longest has {longest} bytes, and the most variables in one are \
         {most}. The most variables times branches in one are {worst}.\n"
    );
    println!("Ended after 60 seconds, or at {} MB.\n", MOST / 1_000_000);
    println!("| Code | wasm | Compiling | compiled | Most memory |");
    println!("| --- | --- | --- | --- | --- |");
    let made = |functions: u32, variables: u32, bytes: usize, shape: Shape| {
        let kind = if shape as usize == line as Shape as usize {
            "a straight line"
        } else {
            "branches"
        };
        let name = format!(
            "{functions} x {} kB, {variables} variables, {kind}",
            bytes as f64 / 1000.0
        );
        (name, code_with(functions, bytes, shape, variables))
    };
    for (name, wasm) in [
        ("the large honest plugin".to_owned(), large.to_vec()),
        made(1, 1000, 1_000_000, line),
        made(1, 1000, 7_000_000, line),
        made(1, 10, 50_000, branches),
        made(1, 100, 50_000, branches),
        made(1, 1000, 5_000, branches),
        made(1, 1000, 10_000, branches),
        made(1, 1000, 20_000, branches),
        made(1, 1000, 50_000, branches),
        made(1, 10, 1_000_000, branches),
        made(1000, 1000, 1_000, line),
        made(16_000, 20, 1_000, branches),
    ] {
        let start = Start {
            give_compiled: true,
            memory: Some(MOST),
            ..usual()
        };
        let mut plugin = Plugin::begin(&start, &wasm, LONG)?;
        plugin.watch_memory(MOST);
        let begun = Instant::now();
        let ready = plugin.wait_until_ready();
        let result = match &ready {
            Ok((took, bytes)) => {
                std::io::copy(
                    &mut std::io::Read::take(&mut plugin.output, *bytes),
                    &mut std::io::sink(),
                )?;
                format!("{:.0} ms | {} kB", milliseconds(*took), bytes / 1000)
            }
            Err(_) => format!("ended after {:.0} ms | ", milliseconds(begun.elapsed())),
        };
        let ended = plugin.end(ready.is_ok())?;
        println!(
            "| {name} | {} kB | {result} | {:.0} MB |",
            wasm.len() / 1000,
            ended.most_memory as f64 / 1e6
        );
    }
    Ok(())
}

pub type Shape = fn(&mut Function, usize, u32);

/// Numbers that go from one variable to the next.
pub fn line(function: &mut Function, bytes: usize, variables: u32) {
    for step in 0.. {
        if function.byte_len() >= bytes {
            break;
        }
        let at = |more: u32| (step * 7 + more * 131) % variables;
        function
            .instructions()
            .local_get(at(0))
            .local_get(at(1))
            .i32_mul()
            .i32_const(77)
            .i32_add()
            .local_set(at(2));
    }
}

/// The same between branches, so that every variable is needed on many ways.
pub fn branches(function: &mut Function, bytes: usize, variables: u32) {
    for step in 0.. {
        if function.byte_len() >= bytes {
            break;
        }
        let at = |more: u32| (step * 7 + more * 131) % variables;
        function
            .instructions()
            .loop_(BlockType::Empty)
            .local_get(at(0))
            .if_(BlockType::Empty)
            .local_get(at(1))
            .local_get(at(2))
            .i32_xor()
            .local_set(at(3))
            .else_()
            .local_get(at(4))
            .local_set(at(5))
            .end()
            .local_get(at(6))
            .br_if(0)
            .end();
    }
}

pub fn code(functions: u32, bytes: usize, shape: Shape) -> Vec<u8> {
    code_with(functions, bytes, shape, 1000)
}

fn code_with(functions: u32, bytes: usize, shape: Shape, variables: u32) -> Vec<u8> {
    let (mut types, mut list, mut code, mut exports) = (
        TypeSection::new(),
        FunctionSection::new(),
        CodeSection::new(),
        ExportSection::new(),
    );
    types.ty().function([ValType::I32, ValType::I32], [ValType::I32]);
    let mut function = Function::new([(variables - 2, ValType::I32)]);
    shape(&mut function, bytes, variables);
    function.instructions().local_get(0).end();
    for _ in 0..functions {
        list.function(0);
        code.function(&function);
    }
    exports.export("call", ExportKind::Func, 0);
    let mut module = Module::new();
    module.section(&types).section(&list).section(&exports).section(&code);
    module.finish()
}
