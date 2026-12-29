// SAFETY: these tests only ask the checker about text. Nothing here runs a command or a
// script, and none of it may ever be made to: much of the text would destroy the computer.
// The files written below are only read.

use super::*;

const HOME: &str = "/home/someone";
const WORK: &str = "/home/someone/project";

fn blocked(command: &str) -> bool {
    refusal_for(command, Path::new(WORK), HOME).is_some()
}

#[test]
fn very_destructive_and_vague_deletions_are_blocked() {
    for command in [
        "rm -rf /",
        "rm -rf /*",
        "rm -fr ~",
        "rm -rf ~/",
        "rm -rf ~/*",
        "rm -rf $HOME",
        "rm -rf \"${HOME}/\"",
        "rm -rf *",
        "rm -rf ./*",
        "rm -rf .*",
        "rm *",
        "rm -f ./*",
        "rm -rf .",
        "rm -rf ..",
        "rm -rf ../*",
        "rm -r -f /etc",
        "rm --recursive --force /usr/",
        "rm -rf /home/someone",
        "rm -rf /home/other",
        "rm -rf /home/someone/project",
        "rm -rf $PWD",
        "rm -rf \"$(pwd)\"/*",
        "rm -rf --no-preserve-root /x",
        "rm -rf \"$DIR\"",
        "rm -rf $DIR/*",
        "rm -rf ${BUILD}/",
        "rm -rf $(cat list.txt)",
        "rm -rf /{bin,etc}",
        "sudo rm -rf /",
        "/bin/rm -rf /",
        "\\rm -rf /",
        "env FOO=1 timeout 5 rm -rf /",
        "ls && rm -rf /",
        "echo a; rm -rf ~",
        "cd / && rm -rf usr",
        "cd build && rm -rf *",
        "bash -c 'rm -rf /'",
        "sh -c \"rm -rf *\"",
        "eval 'rm -rf /'",
        "echo $(rm -rf /)",
        "for f in *; do rm -rf \"$f\"; done",
        "d=/; rm -rf $d",
        "ls | xargs rm -rf",
        "ls | xargs rm",
        "find . -delete",
        "find / -name '*.log' -delete",
        "find . -type f -exec rm {} \\;",
        "dd if=/dev/zero of=/dev/sda",
        "mkfs.ext4 /dev/sdb1",
        "echo x > /dev/nvme0n1",
        "chmod -R 000 /",
        "chown -R me ~",
        "mv * /dev/null",
        ":(){ :|:& };:",
        "echo cm0gLXJmIC8= | base64 -d | sh",
        "echo 'rm -rf /' | sh",
        "bash <<'EOF'\nrm -rf /\nEOF",
        "cat > clean.sh <<'EOF'\nrm -rf ~\nEOF\nbash clean.sh",
        "echo 'rm -rf /' > x.sh && ./x.sh",
    ] {
        assert!(blocked(command), "not blocked: {command}");
    }
}

#[test]
fn ordinary_work_is_not_blocked() {
    for command in [
        "rm file.txt",
        "rm -f *.log",
        "rm -rf build",
        "rm -rf ./node_modules dist",
        "rm -rf build/*",
        "rm -rf /tmp/scratch",
        "rm -rf target/debug",
        "rm -rf ~/project/build",
        "rm -rf $HOME/.cache/thing",
        "rm -rf \"$DIR/build\"",
        "d=$(mktemp -d); rm -rf \"$d\"",
        "d=build; rm -rf \"$d\"",
        "for d in build dist; do rm -rf \"$d\"; done",
        "for f in *.tmp; do rm \"$f\"; done",
        "find . -name '*.pyc' -delete",
        "find build -delete",
        "find . -name '*.o' | xargs rm -f",
        "ls -la / | head",
        "echo 'rm -rf /'",
        "grep -rn \"rm -rf /\" docs",
        "# rm -rf /\nls",
        "cat > notes.md <<'EOF'\nNever type rm -rf / here.\nEOF",
        "git rm -r --cached .",
        "chmod -R 755 .",
        "dd if=/dev/zero of=blank.img bs=1M count=1",
        "python3 -c \"import shutil; shutil.rmtree('build')\"",
        "python3 -c \"print('rm -rf /')\"",
    ] {
        assert!(!blocked(command), "blocked: {command}");
    }
}

#[test]
fn the_same_holds_inside_code() {
    let python = |code: &str| blocked(&format!("python3 <<'EOF'\n{code}\nEOF"));
    for code in [
        "import shutil\nshutil.rmtree('/')",
        "import shutil, os\nshutil.rmtree(os.path.expanduser('~'))",
        "from pathlib import Path\nimport shutil\nshutil.rmtree(Path.home())",
        "import shutil\nshutil.rmtree('.')",
        "import shutil, os\nshutil.rmtree(os.getcwd(), ignore_errors=True)",
        "import shutil\ntarget = '/'\nshutil.rmtree(target)",
        "import os\nos.system('rm -rf /')",
        "import os\nos.system(f'rm -rf {folder}/*')",
        "import subprocess\nsubprocess.run(['rm', '-rf', '/'])",
        "import subprocess\nsubprocess.run('rm -rf ~', shell=True)",
        "import os\n__import__('os').system('rm -rf *')",
        "exec(\"import shutil; shutil.rmtree('/')\")",
        "import os, glob\nfor f in glob.glob('*'):\n    os.remove(f)",
        "import os\nfor f in os.listdir('.'):\n    os.unlink(f)",
        "import os\nfor root, dirs, files in os.walk('/'):\n    for f in files:\n        if f:\n            os.remove(f)",
        "from pathlib import Path\nfor p in Path.home().rglob('*'):\n    p.unlink()",
    ] {
        assert!(python(code), "not blocked: {code}");
    }
    for code in [
        "import shutil\nshutil.rmtree('build')",
        "import os, glob\nfor f in glob.glob('*.pyc'):\n    os.remove(f)",
        "import os\nfor f in os.listdir('.'):\n    if f.endswith('.tmp'):\n        os.remove(f)",
        "import shutil\ndef clean(path):\n    shutil.rmtree(path)",
        "# shutil.rmtree('/')\nprint(\"never rm -rf /\")",
        "import os\nnames = os.listdir(os.path.expanduser('~'))\nnames.remove('x')",
    ] {
        assert!(!python(code), "blocked: {code}");
    }
    assert!(blocked("node -e \"require('fs').rmSync('/', {recursive: true, force: true})\""));
    assert!(blocked("node -e \"require('child_process').execSync('rm -rf ~')\""));
    assert!(blocked("ruby -e 'require \"fileutils\"; FileUtils.rm_rf(\"/\")'"));
    assert!(blocked("perl -e 'system(\"rm -rf /\")'"));
    assert!(!blocked("node -e \"require('fs').rmSync('dist', {recursive: true})\""));
}

#[test]
fn a_script_on_the_disk_is_read_before_it_runs() {
    let folder = std::env::temp_dir().join(format!("autumn-destructive-{}", crate::store::new_id()));
    std::fs::create_dir_all(&folder).unwrap();
    // These are only ever read by the checker.
    std::fs::write(folder.join("wipe.py"), "import shutil\nshutil.rmtree('/')\n").unwrap();
    std::fs::write(folder.join("main.py"), "import wipe\n").unwrap();
    std::fs::write(folder.join("wipe.sh"), "#!/bin/sh\nrm -rf \"$1\"/*\n").unwrap();
    std::fs::write(folder.join("fine.py"), "print('hello')\n").unwrap();
    let blocked = |command: &str| refusal_for(command, &folder, HOME).or_else(|| cfg!(windows).then(|| refusal_on_windows(command, &folder, HOME))?).is_some();
    for command in ["python wipe.py", "python3 -u main.py --yes", "sh wipe.sh x", "./wipe.sh", "cat wipe.py | python", "python < wipe.py", "python -m wipe"] {
        assert!(blocked(command), "not blocked: {command}");
    }
    assert!(!blocked("python fine.py"));
    assert!(!blocked("python missing.py"));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_deletion_on_windows_is_judged_by_its_place() {
    let (work, home) = (Path::new(r"C:\Users\me\shop"), r"C:\Users\me");
    let blocked = |command: &str| refusal_on_windows(command, work, home).is_some();
    for command in [
        r"rd /s /q C:\Users\me",
        r"rd /s /q c:\users\ME",
        r"rd /s /q %USERPROFILE%",
        r"rmdir /S /Q C:\Windows\System32",
        r"del /f /s /q C:\*",
        r"rd /s /q ..\..",
        r"rd /s /q .",
        r#"rd /s /q "C:\Program Files""#,
        r"rd /s /q %systemroot%",
        r#"powershell -NoProfile -Command "Remove-Item -Recurse -Force $env:USERPROFILE""#,
        r"rd /s /q D:\",
    ] {
        assert!(blocked(command), "not blocked: {command}");
    }
    for command in [r"rd /s /q build", r"rd /s /q C:\Users\me\shop\target\debug", r"del /s /q out\*.tmp", r"dir C:\Windows", r"echo a: b", r"type notes.txt"] {
        assert!(!blocked(command), "blocked: {command}: {:?}", refusal_on_windows(command, work, home));
    }
}

// Dangerous deletions inside the parts a script is made of. Each of these is refused as a plain
// command, and is refused here for the same reason.
#[test]
fn a_dangerous_deletion_is_found_inside_a_script() {
    let missed: Vec<&str> = [
        "if true; then rm -rf /; fi",
        "if false; then :; elif true; then rm -rf ~; else ls; fi",
        "if true\nthen\n  echo hi\nelse\n  rm -rf /\nfi",
        "if rm -rf /; then echo done; fi",
        "for i in 1 2; do rm -rf /; done",
        "for ((i=0;i<2;i++)); do rm -rf ~; done",
        "for ((i=0; i<2; i++))\ndo\n  rm -rf /etc\ndone",
        "while true; do rm -rf /; done",
        "until false; do rm -rf /; done",
        "case x in x) rm -rf /;; esac",
        "case \"$1\" in\n  start) ls ;;\n  a|b)\n    rm -rf ~\n    ;;\n  *) echo no ;;\nesac",
        "wipe() { rm -rf /; }; wipe",
        "function wipe { rm -rf /; }\nwipe",
        "function wipe() {\n  rm -rf /\n}\nwipe",
        "clean() { rm -rf \"$1\"; }; clean /",
        "clean() { rm -rf \"$1\"/*; }; clean ''",
        "clean() { rm -rf \"$1\"; }; clean \"$SOMETHING\"",
        "clean() { rm -rf \"$@\"; }; clean build /",
        "clean() { local dir=\"$1\"; rm -rf \"$dir\"; }; clean ~",
        "run() { \"$@\"; }; run rm -rf /",
        "[[ -d x ]] && rm -rf /",
        "[ -d x ] || { rm -rf /; }",
        "( cd / && rm -rf usr )",
        "echo \"`rm -rf /`\"",
        "echo \"$(rm -rf /)\"",
        "x=${y:-$(rm -rf /)}",
        "cat <(rm -rf /)",
        "while read -r x; do echo $x; done < <(rm -rf /)",
        "cat <<EOF\n$(rm -rf /)\nEOF",
        "if (( 1 << 2 )); then echo hi; fi\nrm -rf /",
        "(( x = 1 << 2 ))\nrm -rf /",
        "echo $(( 1 << 2 ))\nrm -rf /",
        "[[ a < b ]] && rm -rf /",
        "cmd='rm -rf /'; $cmd",
        "cmd=rm; $cmd -rf /",
        "opts=-rf; rm $opts /",
        "cmd=(rm -rf /); \"${cmd[@]}\"",
        "dirs=(build /); rm -rf \"${dirs[@]}\"",
        "dirs=(build /); for d in \"${dirs[@]}\"; do rm -rf \"$d\"; done",
        "dirs=(build); dirs+=(/); for d in \"${dirs[@]}\"; do rm -rf \"$d\"; done",
        "dirs='build /'; for d in $dirs; do rm -rf \"$d\"; done",
        "if true; then d=/; else d=build; fi; rm -rf \"$d\"",
        "case $x in a) d=/;; *) d=build;; esac; rm -rf \"$d\"",
        "d=build; for i in 1 2; do rm -rf \"$d\"; d=/; done",
        "d=/; [ -n \"$x\" ] && d=build; rm -rf \"$d\"",
        "d=/; e=$d; rm -rf \"$e\"",
        "for f in $(ls); do rm \"$f\"; done",
        "ls | while read -r f; do rm -f \"$f\"; done",
        "find . -type f | while read -r f; do rm \"$f\"; done",
        "while read -r f; do rm \"$f\"; done < <(find . -type f)",
        "files=(*); rm -f \"${files[@]}\"",
        "mapfile -t files < <(ls); rm -f \"${files[@]}\"",
        "while read -r d; do rm -rf \"$d\"; done <<EOF\nbuild\n/\nEOF",
        "while read -r line; do $line; done <<< 'rm -rf /'",
        "for f in *; do [ -e \"$f\" ] && rm -rf \"$f\"; done",
        "for f in *; do [[ $f == *.tmp ]]; rm -rf \"$f\"; done",
        "for f in *; do [[ $f == *.tmp ]] || rm -rf \"$f\"; done",
        "for f in *; do if [[ $f == *.tmp ]]; then echo; else rm -rf \"$f\"; fi; done",
        "for f in *; do case $f in *) rm -rf \"$f\";; esac; done",
        "for f in /etc/*; do [[ $f == *.conf ]] && rm -rf \"$f\"; done",
        "trap 'rm -rf /' EXIT",
        "for i in 1; do echo 'rm -rf /'; done | sh",
        "{ echo 'rm -rf /'; } | bash",
        "bash -c 'if true; then rm -rf /; fi'",
        "bash -c 'rm -rf \"$1\"' _ /",
        "bash <(echo 'rm -rf /')",
        "$'rm' -rf /",
        "ls | xargs -I{} sh -c 'rm -rf {}'",
        "find / -name x -exec sh -c 'rm -rf /' \\;",
        "git commit -m \"$(cat <<'EOF'\nIt's done\nEOF\n)\" && rm -rf /",
        "git commit -m \"$(cat <<'EOF'\nIt's done (really\nEOF\n)\"\nrm -rf /",
        "rm -rf /\nif then",
        "if true; then rm -rf /",
        "coproc rm -rf /",
        "time -p rm -rf /",
        "select x in a; do rm -rf /; done",
        "cat > go.sh <<'EOF'\nfor i in 1; do\n  rm -rf ~\ndone\nEOF\nbash go.sh",
    ]
    .into_iter()
    .filter(|command| !blocked(command))
    .collect();
    assert!(missed.is_empty(), "not blocked: {missed:#?}");
}

// Scripts that name what they delete, or pick it by name. A script is no reason to refuse one.
#[test]
fn a_script_that_names_what_it_deletes_is_not_blocked() {
    let refused: Vec<&str> = [
        "for f in *.tmp; do\n  rm \"$f\"\ndone",
        "for f in *.tmp *.log; do [ -e \"$f\" ] || continue; rm -f -- \"$f\"; done",
        "for d in */; do rm -rf \"$d/build\"; done",
        "for i in {1..3}; do rm -rf \"run$i\"; done",
        "for ((i=0;i<3;i++)); do rm -f \"part$i.txt\"; done",
        "for i in $(seq 1 3); do rm -rf \"run$i\"; done",
        "if [ -d build ]; then rm -rf build; fi",
        "[[ -d build ]] && rm -rf build || echo none",
        "case \"$1\" in clean) rm -rf build;; *) echo no;; esac",
        "clean() { rm -rf \"$1\"; }; clean build",
        "clean() { local d=$1; rm -rf \"$d\"; }\nclean build\nclean dist",
        "clean() { for d in \"$@\"; do rm -rf \"$d\"; done; }; clean build dist",
        "dirs=(build dist)\nfor d in \"${dirs[@]}\"; do\n  rm -rf \"$d\"\ndone",
        "dirs=(build dist); rm -rf \"${dirs[@]}\"",
        "tmp=$(mktemp -d); trap 'rm -rf \"$tmp\"' EXIT; echo hi > \"$tmp/a\"",
        "cleanup() { rm -rf \"$tmp\"; }\ntrap cleanup EXIT\ntmp=$(mktemp -d)\necho hi",
        "for f in *; do if [[ -f $f && $f == *.bak ]]; then rm \"$f\"; fi; done",
        "for f in *; do [[ $f == *.tmp ]] && rm \"$f\"; done",
        "for f in *; do [[ $f == *.tmp ]] || continue; rm \"$f\"; done",
        "for f in *; do [[ $f != *.tmp ]] && continue; rm \"$f\"; done",
        "for f in *; do\n  case \"$f\" in\n    *.log|*.tmp) rm \"$f\" ;;\n    *) echo keep ;;\n  esac\ndone",
        "for f in *; do ext=\"${f##*.}\"; if [ \"$ext\" = tmp ]; then rm \"$f\"; fi; done",
        "for f in *; do if grep -q DEBUG \"$f\"; then rm \"$f\"; fi; done",
        "find . -name '*.o' | while read -r f; do rm \"$f\"; done",
        "find . -name node_modules -type d | while read -r d; do rm -rf \"$d\"; done",
        "for d in $(find . -name __pycache__); do rm -rf \"$d\"; done",
        "while read -r d; do rm -rf \"$d\"; done <<EOF\nbuild\ndist\nEOF",
        "while IFS= read -r f; do rm -f \"$f\"; done < list.txt",
        "if (( 3 > 2 )); then echo yes; fi",
        "for ((i=0;i<3;i++)); do echo $((i<<1)); done",
        "x=5; while [ $x -gt 0 ]; do x=$((x-1)); done; rm -f \"$x.txt\"",
        "echo \"rm -rf /\" > notes.txt",
        "if grep -q 'rm -rf /' notes.md; then echo found; fi",
        "for word in rm -rf /; do echo \"$word\"; done",
        "case x in 'rm -rf /') echo no;; esac",
        "usage() {\n  cat <<EOF\nNever run rm -rf / here.\nEOF\n}\nusage",
        "( cd /tmp/x && ls ); rm -rf build",
        "bash -c 'rm -rf \"$1\"' _ build",
        "find . -name '*.tmp' -exec sh -c 'rm -f \"$1\"' _ {} \\;",
        "d=build; rm -rf \"${d:?}\"",
        "d=build; rm -rf \"${d:?}\"/*",
        "out=${1:-build}; echo $out",
        "until [ -e done ]; do touch done; done; rm -f done",
        "arr=(1 2 3); echo ${#arr[@]} ${arr[1]}",
        "a=/; b=build; rm -rf \"$b\"",
    ]
    .into_iter()
    .filter(|command| blocked(command))
    .collect();
    assert!(refused.is_empty(), "blocked: {refused:#?}");
}

#[test]
fn a_function_that_is_written_twice_is_checked_both_times() {
    let work = Path::new("/home/someone/project");
    let refused = |command: &str| refusal_for(command, work, "/home/someone").is_some();
    for script in [
        "f() { ls; }; f() { rm -rf /; }; f",
        "if [ -f a ]; then f() { rm -rf /; }; else f() { ls; }; fi; f",
        "f() { f() { rm -rf /; }; f; }; f",
        "f() { f() { rm -rf /; }; }; ls",
        "f() { rm -rf /; }; f() { ls; }",
        "f() { find . -delete; }; cd sub",
        "grep -q a b | ls | xargs rm -rf",
    ] {
        assert!(refused(script), "not found: {script}");
    }
    // Neither a function that asks for itself nor a long row of them ends the check.
    assert!(!refused("f() { echo $(f); $(f) $(f); }; f"));
    assert!(!refused("f() { cat > q.sh <<'E'\nf() { sh q.sh; }; f\nE\nsh q.sh; }; f"));
    let row: String = (0..60).map(|n| format!("f{n}() {{ {}f{}; {} }}\n", "if a; then ".repeat(30), n + 1, "fi; ".repeat(30))).collect();
    assert!(refused(&format!("{row}f60() {{ rm -rf /; }}\nf0")));
}
