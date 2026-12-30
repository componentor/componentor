//! Files that aren't plugins, and plugins that are hard to compile. And that finished code is kept.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use componentor_plugin_host::limits::Limits;
use componentor_plugin_host::{CannotStart, Host, Plugin, Settings};
use serde_json::json;
use tempfile::TempDir;
use wasm_encoder::{
    BlockType, CodeSection, ExportKind, ExportSection, Function, FunctionSection, Module, TypeSection, ValType,
};

use crate::support::{PATIENT, Programs, StandIn, VERSION, plugin_file};

/// A host of its own, with nothing kept.
struct Alone {
    folder: TempDir,
    host: Host,
    programs: Arc<Programs>,
}

fn alone(settings: Settings) -> Alone {
    let folder = tempfile::tempdir().unwrap();
    let programs = Arc::new(Programs::default());
    let host = Host::new(
        folder.path().join("code"),
        VERSION,
        Arc::clone(&programs) as _,
        settings,
    );
    Alone { folder, host, programs }
}

impl Alone {
    async fn start(&self, name: &str, wasm: &[u8]) -> Result<Plugin, CannotStart> {
        let file = self.folder.path().join(format!("{name}.wasm"));
        fs::write(&file, wasm).unwrap();
        self.host.start(name, &file, Arc::new(StandIn::default())).await
    }

    fn compiled(&self) -> u32 {
        self.programs.compilers.load(Ordering::Relaxed)
    }

    /// The files with finished code.
    fn kept(&self, name: &str) -> Vec<PathBuf> {
        let files = fs::read_dir(self.folder.path().join("code").join(name)).unwrap();
        files.map(|file| file.unwrap().path()).collect()
    }
}

/// A module that exports one function with this many variables, and code between branches that uses all of them. The
/// compiler has to think of every variable on every way.
fn hard(variables: u32, bytes: usize) -> Vec<u8> {
    let mut types = TypeSection::new();
    types.ty().function([ValType::I32, ValType::I32], [ValType::I64]);
    let mut function = Function::new([(variables - 2, ValType::I32)]);
    let mut step = 0;
    while function.byte_len() < bytes {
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
        step += 1;
    }
    function.instructions().i64_const(0).end();
    let mut module = Module::new();
    let (mut list, mut exports, mut code) = (FunctionSection::new(), ExportSection::new(), CodeSection::new());
    list.function(0);
    exports.export("call", ExportKind::Func, 0);
    code.function(&function);
    module.section(&types).section(&list).section(&exports).section(&code);
    module.finish()
}

#[tokio::test]
async fn what_isnt_a_plugin_is_refused() {
    let alone = alone(Settings::default());
    let honest = fs::read(plugin_file()).unwrap();
    for (name, file, why) in [
        ("another-kind", &b"MZ\x90 this is no plugin"[..], "magic header"),
        ("text", b"(module)", "magic header"),
        ("nothing", b"", "unexpected end"),
        ("half", &honest[..honest.len() / 2], "unexpected end"),
        ("without-memory", &hard(10, 100), "it has no `memory`"),
        // The engine has a limit of its own for one function.
        ("one-long-function", &hard(10, 7_800_000), "exceeds limit"),
    ] {
        match alone.start(name, file).await {
            Err(CannotStart::Plugin(said)) => assert!(said.contains(why), "{name}: {said}"),
            other => panic!("{name}: {other:?}"),
        }
    }
    let too_large = vec![0; 8_000_001];
    assert_eq!(
        alone.start("large", &too_large).await.unwrap_err(),
        CannotStart::TooLarge
    );
    assert_eq!(alone.start("../other", &honest).await.unwrap_err(), CannotStart::Name);
}

/// Something that no plugin may import.
#[tokio::test]
async fn it_can_only_import_the_one_function() {
    let mut types = TypeSection::new();
    types.ty().function([], []);
    let mut imports = wasm_encoder::ImportSection::new();
    imports.import(
        "wasi_snapshot_preview1",
        "fd_write",
        wasm_encoder::EntityType::Function(0),
    );
    let mut memories = wasm_encoder::MemorySection::new();
    let memory = wasm_encoder::MemoryType {
        minimum: 1,
        maximum: None,
        memory64: false,
        shared: false,
        page_size_log2: None,
    };
    memories.memory(memory);
    let mut exports = ExportSection::new();
    exports.export("memory", ExportKind::Memory, 0);
    exports.export("reserve", ExportKind::Func, 0);
    exports.export("call", ExportKind::Func, 0);
    let mut module = Module::new();
    module
        .section(&types)
        .section(&imports)
        .section(&memories)
        .section(&exports);
    let started = alone(Settings::default()).start("files", &module.finish()).await;
    assert!(
        matches!(&started, Err(CannotStart::Plugin(why)) if why.contains("wasi_snapshot_preview1")),
        "{started:?}"
    );
}

/// Memory for several threads isn't counted as other memory is, so nobody gets it.
#[tokio::test]
async fn it_can_not_have_threads() {
    let shared = wasm_encoder::MemoryType {
        minimum: 1,
        maximum: Some(65_536),
        memory64: false,
        shared: true,
        page_size_log2: None,
    };
    let started = alone(Settings::default())
        .start("threads", &asks_for_ever(shared))
        .await;
    assert!(
        matches!(&started, Err(CannotStart::Plugin(why)) if why.contains("thread") || why.contains("shared")),
        "{started:?}"
    );
}

/// One that asks the site when it should only make room for the answer to a question, and again for the answer to that.
fn asks_for_ever(memory: wasm_encoder::MemoryType) -> Vec<u8> {
    let mut types = TypeSection::new();
    types.ty().function([ValType::I32, ValType::I32], [ValType::I64]);
    types.ty().function([ValType::I32], [ValType::I32]);
    let mut imports = wasm_encoder::ImportSection::new();
    imports.import("site", "ask", wasm_encoder::EntityType::Function(0));
    let mut functions = FunctionSection::new();
    functions.function(1).function(0);
    let mut memories = wasm_encoder::MemorySection::new();
    memories.memory(memory);
    let mut exports = ExportSection::new();
    exports.export("memory", ExportKind::Memory, 0);
    exports.export("reserve", ExportKind::Func, 1);
    exports.export("call", ExportKind::Func, 2);
    let mut reserve = Function::new([]);
    reserve
        .instructions()
        .i32_const(0)
        .i32_const(3)
        .call(0)
        .drop()
        .i32_const(1_024)
        .end();
    let mut call = Function::new([]);
    call.instructions().i64_const(0).end();
    let mut code = CodeSection::new();
    code.function(&reserve).function(&call);
    let mut data = wasm_encoder::DataSection::new();
    data.active(0, &wasm_encoder::ConstExpr::i32_const(0), *b"\"a\"");
    let mut module = Module::new();
    module
        .section(&types)
        .section(&imports)
        .section(&functions)
        .section(&memories)
        .section(&exports)
        .section(&code)
        .section(&data);
    module.finish()
}

#[tokio::test]
async fn one_that_asks_while_it_is_answered_is_stopped() {
    let memory = wasm_encoder::MemoryType {
        minimum: 1,
        maximum: None,
        memory64: false,
        shared: false,
        page_size_log2: None,
    };
    let alone = alone(Settings::default());
    let plugin = alone.start("asks", &asks_for_ever(memory)).await.unwrap();
    let program = plugin.program();
    let deep = Limits {
        questions: 1_000_000,
        ..PATIENT
    };
    for (limits, why) in [
        (PATIENT, "asked too often"),
        (deep, "call stack exhausted"),
        (PATIENT, "asked too often"),
    ] {
        let failed = plugin.call_within(limits, "any", &json!(null)).await.unwrap_err();
        assert!(failed.to_string().contains(why), "{failed}");
        assert_eq!(plugin.program(), program, "its program goes on");
    }
}

/// A plugin with this table, and a function that has this kind of a reference as its own.
fn with_table(elements: u64, kept: wasm_encoder::RefType) -> Vec<u8> {
    let mut types = TypeSection::new();
    types.ty().function([ValType::I32, ValType::I32], [ValType::I64]);
    types.ty().function([ValType::I32], [ValType::I32]);
    let mut functions = FunctionSection::new();
    functions.function(1).function(0);
    let mut tables = wasm_encoder::TableSection::new();
    tables.table(wasm_encoder::TableType {
        element_type: wasm_encoder::RefType::FUNCREF,
        minimum: elements,
        maximum: None,
        table64: false,
        shared: false,
    });
    let mut memories = wasm_encoder::MemorySection::new();
    memories.memory(wasm_encoder::MemoryType {
        minimum: 1,
        maximum: None,
        memory64: false,
        shared: false,
        page_size_log2: None,
    });
    let mut exports = ExportSection::new();
    exports.export("memory", ExportKind::Memory, 0);
    exports.export("reserve", ExportKind::Func, 0);
    exports.export("call", ExportKind::Func, 1);
    let mut reserve = Function::new([(1, ValType::Ref(kept))]);
    reserve.instructions().i32_const(1_024).end();
    let mut call = Function::new([]);
    call.instructions().i64_const(0).end();
    let mut code = CodeSection::new();
    code.function(&reserve).function(&call);
    let mut module = Module::new();
    module
        .section(&types)
        .section(&functions)
        .section(&tables)
        .section(&memories)
        .section(&exports)
        .section(&code);
    module.finish()
}

/// The engine only counts the elements of a table, and not what they take of memory.
#[tokio::test]
async fn a_table_is_memory_too() {
    let alone = alone(Settings {
        memory: Settings::BESIDES + (300 << 10),
        ..Settings::default()
    });
    for (name, elements, has_room) in [("small", 1_000, true), ("large", 90_000, false)] {
        let plugin = alone
            .start(name, &with_table(elements, wasm_encoder::RefType::FUNCREF))
            .await
            .unwrap();
        let failed = plugin.call_within(PATIENT, "any", &json!(null)).await.unwrap_err();
        // Its answer is empty, which isn't an answer either. But then it was there.
        assert_eq!(!failed.to_string().contains("table"), has_room, "{name}: {failed}");
    }
}

/// New kinds of references come with the engine, and a plugin needs none of them.
#[tokio::test]
async fn it_only_has_the_references_that_it_needs() {
    let typed = wasm_encoder::RefType {
        nullable: true,
        heap_type: wasm_encoder::HeapType::Concrete(0),
    };
    let started = alone(Settings::default()).start("typed", &with_table(1, typed)).await;
    assert!(
        matches!(&started, Err(CannotStart::Plugin(why)) if why.contains("reference")),
        "{started:?}"
    );
}

/// 50 kB that would take gigabytes and many seconds.
#[tokio::test]
async fn one_that_is_hard_to_compile_is_stopped() {
    let hard = hard(1_000, 50_000);
    let little_memory = Settings {
        compiling_memory: 200 << 20,
        ..Settings::default()
    };
    let little_time = Settings {
        compiling_time: Duration::from_millis(300),
        // As much as it could want in that time.
        compiling_memory: 2_000 << 20,
        ..Settings::default()
    };
    for (settings, why) in [(little_memory, ""), (little_time, "it took too long")] {
        let since = Instant::now();
        match alone(settings).start("hard", &hard).await {
            Err(CannotStart::Compiling(said)) => assert!(said.contains(why), "{said}"),
            other => panic!("{other:?}"),
        }
        assert!(since.elapsed() < Duration::from_secs(30), "{:?}", since.elapsed());
    }
}

#[tokio::test]
async fn finished_code_is_kept_and_checked() {
    let alone = alone(Settings::default());
    let honest = fs::read(plugin_file()).unwrap();
    let works = async |plugin: Plugin| {
        let answer = plugin.call_within(PATIENT, "title", &json!("...")).await;
        assert_eq!(answer, Ok(json!("…")));
    };
    works(alone.start("one", &honest).await.unwrap()).await;
    works(alone.start("one", &honest).await.unwrap()).await;
    assert_eq!(alone.compiled(), 1);

    // Damaged on the disk.
    let [kept] = &alone.kept("one")[..] else { panic!() };
    let whole = fs::read(kept).unwrap();
    fs::write(kept, &whole[..whole.len() - 1]).unwrap();
    works(alone.start("one", &honest).await.unwrap()).await;
    assert_eq!(alone.compiled(), 2);

    // Of another engine or computer: whole, and still not right.
    let other = b"finished by something else";
    fs::write(
        kept,
        [&<[u8; 32]>::from(sha2::Sha256::digest(other))[..], other].concat(),
    )
    .unwrap();
    works(alone.start("one", &honest).await.unwrap()).await;
    assert_eq!(alone.compiled(), 3);

    // Another plugin never gets this one's, also when it's the same file.
    works(alone.start("two", &honest).await.unwrap()).await;
    assert_eq!(alone.compiled(), 4);
    assert_eq!((alone.kept("one").len(), alone.kept("two").len()), (1, 1));
}

/// What was looked at when it was installed is what runs, also later.
#[tokio::test]
async fn a_file_that_changed_isnt_used() {
    let alone = alone(Settings {
        replaced_after_calls: 1,
        ..Settings::default()
    });
    let plugin = alone.start("one", &fs::read(plugin_file()).unwrap()).await.unwrap();
    fs::write(alone.folder.path().join("one.wasm"), hard(10, 100)).unwrap();
    fs::remove_file(&alone.kept("one")[0]).unwrap();
    let program = plugin.program();
    // Its program is replaced after this call, which doesn't work. The old one goes on.
    for _ in 0..3 {
        assert_eq!(plugin.call_within(PATIENT, "count", &json!(null)).await, Ok(json!(0)));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(plugin.program(), program);
    assert_eq!(alone.compiled(), 1);
}

use sha2::Digest as _;
