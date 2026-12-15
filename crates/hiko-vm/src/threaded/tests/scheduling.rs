use super::{compile, compile_file, test_program_path};
use crate::threaded::ThreadedRuntime;

#[test]
fn test_threaded_single_process() {
    let program =
        compile("import __Builtin.Stdio\nval _ = BuiltinStdio.println \"hello threaded\"");
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["hello threaded\n"]);
    runtime.check_invariants().unwrap();
}

#[test]
fn test_threaded_monitor_does_not_stop_while_root_is_between_slices() {
    // While a slice runs, its process is out of the table. The monitor
    // must not mistake the moment it is put back for "all done".
    let program = compile(
        "import __Builtin.Stdio\n\
             fun loop n = if n = 0 then 0 else loop (n - 1)\n\
             val _ = loop 300000\n\
             val _ = BuiltinStdio.println \"finished\"",
    );
    for _ in 0..20 {
        let runtime = ThreadedRuntime::new(1);
        let pid = runtime.spawn_root(program.clone());
        runtime.run_to_completion().unwrap();
        assert_eq!(runtime.table.get_output(pid), vec!["finished\n"]);
    }
}

#[test]
fn test_threaded_zero_workers_clamps_to_one() {
    let program =
        compile("import __Builtin.Stdio\nval _ = BuiltinStdio.println \"hello threaded\"");
    let runtime = ThreadedRuntime::new(0);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["hello threaded\n"]);
}

/// Children that capture the same list share one serialization of it
/// in the parent; each still gets its own copy.
#[test]
fn test_threaded_children_capturing_the_same_list() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             fun range (n, acc) = if n = 0 then acc else range (n - 1, n :: acc)\n\
             fun sum (xs, acc : Int) = case xs of [] => acc | x :: r => sum (r, acc + x)\n\
             fun run () =\n\
               let\n\
                 val xs = range (1000, [])\n\
                 val ys = range (10, [])\n\
                 val a = BuiltinFiber.spawn (fn () => sum (xs, 0))\n\
                 val b = BuiltinFiber.spawn (fn () => sum (xs, 1))\n\
                 val c = BuiltinFiber.spawn (fn () => sum (ys, 0))\n\
               in\n\
                 (BuiltinFiber.await a, BuiltinFiber.await b, BuiltinFiber.await c)\n\
               end\n\
             val (a, b, c) = run ()\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string a ^ \" \" ^ BuiltinInt.to_string b ^ \" \" ^ BuiltinInt.to_string c)",
    );
    let runtime = ThreadedRuntime::new(2);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    assert_eq!(runtime.table.get_output(pid), vec!["500500 500501 55\n"]);
}

#[test]
fn test_threaded_many_processes() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             fun make n = BuiltinFiber.spawn (fn () => n * 2)\n\
             val c1 = make 1\n\
             val c2 = make 2\n\
             val c3 = make 3\n\
             val c4 = make 4\n\
             val c5 = make 5\n\
             val r1 = BuiltinFiber.await c1\n\
             val r2 = BuiltinFiber.await c2\n\
             val r3 = BuiltinFiber.await c3\n\
             val r4 = BuiltinFiber.await c4\n\
             val r5 = BuiltinFiber.await c5\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (r1 + r2 + r3 + r4 + r5))",
    );
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["30\n"]);
}

#[test]
fn test_stdlib_fiber_module() {
    let program = compile_file(&test_program_path("test_fiber.hml"));
    let runtime = ThreadedRuntime::new(1);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    let status = runtime
        .table
        .processes()
        .get(&pid)
        .map(|process| format!("{:?}", process.status))
        .unwrap_or_else(|| "<missing>".into());
    assert_eq!(status, "Done");
    assert_eq!(output, vec!["fiber tests passed\n"]);
}

#[test]
fn test_multiworker_many_children() {
    let program = compile(
        "import __Builtin.Fiber\n\
             import __Builtin.Stdio\n\
             import __Builtin.Int\n\
             fun make n = BuiltinFiber.spawn (fn () => n * 2)\n\
             val c1 = make 1\n\
             val c2 = make 2\n\
             val c3 = make 3\n\
             val c4 = make 4\n\
             val c5 = make 5\n\
             val r1 = BuiltinFiber.await c1\n\
             val r2 = BuiltinFiber.await c2\n\
             val r3 = BuiltinFiber.await c3\n\
             val r4 = BuiltinFiber.await c4\n\
             val r5 = BuiltinFiber.await c5\n\
             val _ = BuiltinStdio.println (BuiltinInt.to_string (r1 + r2 + r3 + r4 + r5))",
    );
    let runtime = ThreadedRuntime::new(4);
    let pid = runtime.spawn_root(program);
    runtime.run_to_completion().unwrap();
    let output = runtime.table.get_output(pid);
    assert_eq!(output, vec!["30\n"]);
}
