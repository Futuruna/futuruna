use std::path::Path;
use std::process::Command;

#[test]
fn native_inout_push_retains_mutation_without_infecting_shadowed_loop_values() {
    // Preserve the existing native inout ABI. Interpreter inout parity is
    // tracked separately; ordinary push parity is covered below.
    let source = r#"
> append(values: inout List(Int)) -> () {
    for values in [[1]] {
        = next = push(values, 2)
        @ print(show(next))
    }
    push(values, 3)
}
= values = [0]
append(values)
@ print(show(values))
"#;
    let path = std::env::temp_dir().join(format!(
        "futuruna-inout-push-{}-{}.runa",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    ));
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_runa"))
        .arg("run")
        .arg(&path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "[1, 2]\n[0, 3]\n");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn website_greeting_fibonacci_and_boot_examples_match_both_backends() {
    let website = include_str!("../website/src/main.rs");
    for (name, hashes) in [("HELLO", "#"), ("FIBONACCI", "#"), ("BOOT", "##")] {
        let start = format!("const EXAMPLE_{name}: &str = r{hashes}\"");
        let end = format!("\"{hashes};");
        let source = website
            .split_once(&start)
            .expect("website example start")
            .1
            .split_once(&end)
            .expect("website example end")
            .0;
        let path = std::env::temp_dir().join(format!(
            "futuruna-list-example-{name}-{}-{}.runa",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        std::fs::write(&path, source).unwrap();
        // Compare authored print effects. The ordinary interpreter CLI also
        // echoes its final non-Unit value after a stream subscription.
        let interpreted = Command::new(env!("CARGO_BIN_EXE_runa"))
            .arg("__test-file")
            .arg(&path)
            .output()
            .unwrap();
        assert!(interpreted.status.success(), "{name}: {interpreted:?}");
        assert!(!interpreted.stdout.is_empty(), "{name} must execute");
        let native = Command::new(env!("CARGO_BIN_EXE_runa"))
            .arg("run")
            .arg(&path)
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_BUILD_JOBS", "1")
            .output()
            .unwrap();
        assert!(native.status.success(), "{name}: {native:?}");
        assert_eq!(
            String::from_utf8_lossy(&native.stdout),
            String::from_utf8_lossy(&interpreted.stdout),
            "{name}"
        );
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn empty_list_accumulators_infer_elements_without_leaking_between_scopes() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/differential/corpus/empty_list_accumulators.runa");
    for native in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_runa"));
        if native {
            command.arg("run");
        }
        let output = command.arg(&fixture).output().unwrap();
        assert!(output.status.success(), "native={native}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "hi hi hi\nzero=\n[0, 1, 2]\nAlice\nBob\nglobal,global\n[]\n[0, 1]:second"
        );
    }
}

#[test]
fn authored_push_functions_and_local_callable_values_keep_their_identity() {
    for (index, source) in [
        "> push(left: Int, right: Int) -> Int { left + right }\n@ print(show(push(2, 3)))\n",
        "> use_push() -> Int { = push = |left: Int, right: Int| left + right; push(2, 3) }\n@ print(show(use_push()))\n",
    ]
    .into_iter()
    .enumerate()
    {
        let path = std::env::temp_dir().join(format!(
            "futuruna-authored-push-{}-{index}-{}.runa",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        std::fs::write(&path, source).unwrap();
        for native in [false, true] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_runa"));
            if native {
                command.arg("run");
            }
            let output = command.arg(&path).output().unwrap();
            assert!(output.status.success(), "{index}, native={native}: {output:?}");
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "5");
        }
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn push_returns_a_list_and_evaluates_arguments_once_before_internal_bindings() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/differential/corpus/list_push_value.runa");
    for native in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_runa"));
        if native {
            command.arg("run");
        }
        let output = command.arg(&fixture).output().unwrap();
        assert!(
            output.status.success(),
            "native={native}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "hi hi hi\n0\n[1, 9]\n[1]\n[1, 2]\nleft\nright\n[3, 4]"
        );
    }
}
