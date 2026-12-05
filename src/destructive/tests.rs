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
    let blocked = |command: &str| refusal_for(command, &folder, HOME).is_some();
    for command in ["python wipe.py", "python3 -u main.py --yes", "sh wipe.sh x", "./wipe.sh", "cat wipe.py | python", "python < wipe.py", "python -m wipe"] {
        assert!(blocked(command), "not blocked: {command}");
    }
    assert!(!blocked("python fine.py"));
    assert!(!blocked("python missing.py"));
    std::fs::remove_dir_all(&folder).unwrap();
}
