use super::*;

// A script written out by its structure, so a test can say what was read in one line.
fn show(script: &Script) -> String {
    let mut out = String::new();
    for (n, step) in script.iter().enumerate() {
        out.push_str(match step.link {
            _ if n == 0 => "",
            Link::Then => "; ",
            Link::And => " && ",
            Link::Or => " || ",
            Link::Pipe => " | ",
        });
        if step.negated {
            out.push_str("! ");
        }
        for inner in &step.inner {
            out.push_str(&format!("<{}>", show(inner)));
        }
        let texts = |words: &[Word]| words.iter().map(|w| w.text.clone()).collect::<Vec<_>>().join(" ");
        out.push_str(&match &step.node {
            Node::Simple { words, arrays } => {
                let lists: String = arrays.iter().map(|(name, list)| format!("{name}=[{}]", texts(list))).collect();
                format!("{lists}{}", texts(words))
            }
            Node::Test(words) => format!("[[{}]]", words.join(" ")),
            Node::Arithmetic => "((..))".into(),
            Node::If { arms, other } => {
                let arms: Vec<String> = arms.iter().map(|(test, body)| format!("{} then {}", show(test), show(body))).collect();
                format!("if({} else {})", arms.join(" elif "), show(other))
            }
            Node::Loop { test, body } => format!("loop({} do {})", show(test), show(body)),
            Node::For { name, among, body } => {
                format!("for({name} in {} do {})", among.as_ref().map_or("args".into(), |list| texts(list)), show(body))
            }
            Node::Case { word, arms } => {
                let arms: Vec<String> = arms.iter().map(|(patterns, body)| format!("{} => {}", patterns.join("|"), show(body))).collect();
                format!("case({} {})", word.text, arms.join(", "))
            }
            Node::Group(inner) => format!("{{{}}}", show(inner)),
            Node::Subshell(inner) => format!("({})", show(inner)),
            Node::Function { name, body } => format!("fn {name} {}", show(body)),
        });
        for redirect in &step.redirects {
            out.push_str(&format!(" {}{}", redirect.op, redirect.word));
            if let Some(body) = &redirect.body {
                out.push_str(&format!("{body:?}"));
            }
        }
    }
    out
}

fn read(text: &str) -> String {
    show(&parse(text).expect("the script is not nested deeply"))
}

#[test]
fn every_kind_of_block_is_read() {
    for (text, want) in [
        ("ls -la | grep x && echo yes || echo no; pwd", "ls -la | grep x && echo yes || echo no; pwd"),
        ("if a; then b; elif c; then d; else e; fi", "if(a then b elif c then d else e)"),
        ("if a\nthen\n  b\nfi\nc", "if(a then b else ); c"),
        ("while a; do b; done | c", "loop(a do b) | c"),
        ("until a\ndo b\ndone > out", "loop(a do b) >out"),
        ("for x in a \"b c\" $d; do echo $x; done", "for(x in a b c $d do echo $x)"),
        ("for x\ndo echo $x; done", "for(x in args do echo $x)"),
        ("for ((i=0; i<3; i++)); do echo $i; done", "<i=0; i <3; i++>for(i in 0 do echo $i)"),
        ("for((i=0;i<3;i++)) { echo $i; }", "<i=0; i <3; i++>for(i in 0 do echo $i)"),
        ("case $x in a|b) c;; (d) e;& *) f; esac", "case($x a|b => c, d => e, * => f)"),
        ("case $x in\n  a)\n    b\n    ;;\n  *.log) c ;;\nesac", "case($x a => b, *.log => c)"),
        ("f() { a; b; }; f x", "fn f {a; b}; f x"),
        ("function f {\n  a\n}\nfunction g() ( b )", "fn f {a}; fn g (b)"),
        ("{ a; b; } 2>/dev/null", "{a; b} >/dev/null"),
        ("(a; b) & c", "(a; b); c"),
        ("! a && ! { b; }", "! a && ! {b}"),
        ("time -p a; coproc b; coproc N { c; }", "a; b; {c}"),
        ("[[ $f == *.tmp && -f $f ]] && a", "[[$f == *.tmp && -f $f]] && a"),
        ("[[ $f =~ ^(a|b)+$ ]]; a", "[[$f =~ ^(a|b)+$]]; a"),
        ("[[ a < b ]]&&c", "[[a < b]] && c"),
        ("(( x = 1 << 2 ))\na", "<x = 1 <<2\"\">((..)); a"),
        ("a=(1 \"2 3\" $b); a+=(4)", "a=[1 2 3 $b]; a+=[4]"),
        ("a <<EOF | b\none\ntwo\nEOF\nc", "a <<EOF\"one\\ntwo\\n\" | b; c"),
        ("a <<-'E'\n\tone\n\tE\nc", "a <<-E\"one\\n\"; c"),
        ("a <<< 'x y' 2>&1", "a <<<x y >1"),
        ("a # one ; b\nc", "a; c"),
        ("a \\\n  b", "a b"),
        ("rm -rf !(keep)", "rm -rf !(keep)"),
        ("$'a\\tb\\x41' $\"c\"", "a\tbA c"),
        ("echo {a,b} {1..3} }", "echo {a,b} {1..3} }"),
    ] {
        assert_eq!(read(text), want, "{text}");
    }
}

#[test]
fn the_commands_of_a_substitution_are_read_wherever_it_stands() {
    for (text, want) in [
        ("a $(b c)", "<b c>a $(b c)"),
        ("a \"x $(b \"$(c)\") y\"", "<<c>b $(c)>a x $(b \"$(c)\") y"),
        ("a `b`", "<b>a $(b)"),
        ("a \"`b`\"", "<b>a $(b)"),
        ("a '$(b)'", "a $(b)"),
        ("a <(b) >(c)", "<b><c>a <(b) >(c)"),
        ("while read x; do y; done < <(b)", "<b>loop(read x do y) <<(b)"),
        ("x=${y:-$(b)}", "<b>x=${y:-$(b)}"),
        ("a <<EOF\n$(b)\nEOF", "<b>a <<EOF\"$(b)\\n\""),
        ("a <<'EOF'\n$(b)\nEOF", "a <<EOF\"$(b)\\n\""),
        ("a $((1 << 2)); c", "a $((1 << 2)); c"),
        ("a $(( $(b) + 1 ))", "<b>a $(( $(b) + 1 ))"),
        ("for x in $(b); do c; done", "<b>for(x in $(b) do c)"),
        ("a \"$(cat <<'EOF'\nIt's (open\nEOF\n)\" && c", "<cat <<EOF\"It's (open\\n\">a $(cat <<'EOF'\nIt's (open\nEOF\n) && c"),
        ("a $(case x in y) b;; esac); c", "<case(x y => b)>a $(case x in y) b;; esac); c"),
    ] {
        assert_eq!(read(text), want, "{text}");
    }
}

// The shell runs what stands before a mistake, so nothing may get lost around one.
#[test]
fn no_command_is_lost_in_a_script_with_a_mistake() {
    for text in [
        "HERE\nif then",
        "if true; then HERE",
        "fi; HERE",
        "done HERE",
        "for x in a; do HERE",
        "case x in HERE",
        "case x in a) HERE",
        "case x in a b c\nHERE",
        "{ HERE",
        "( HERE",
        "((; HERE",
        "[[ a; HERE",
        "[[ a\nHERE",
        "f() HERE",
        "a $(HERE",
        "a \"$(HERE",
        "a <(HERE",
        "echo a) HERE",
        "}; HERE",
        ";; HERE",
        "& && | HERE",
        "if a; done; HERE; fi",
    ] {
        let text = text.replace("HERE", "found it");
        assert!(read(&text).contains("found it"), "{text}: {}", read(&text));
    }
}

#[test]
fn a_script_nested_without_end_is_given_up_quickly() {
    let began = std::time::Instant::now();
    for part in ["$(", "(", "((", "{ ", "if ", "\"$(", "${", "`", "[[ ", "<(", "x=(", "!(", "a!(", "f() ", "case x in a) ", "\"${x:-\"$(", "'", "\"", "<<E\n"] {
        let _ = parse(&part.repeat(10_000));
        let _ = parse(&format!("{}{}", part.repeat(5_000), ") } ] fi done esac ".repeat(5_000)));
    }
    assert!(parse(&"$(".repeat(100)).is_none());
    assert!(parse(&"{ ".repeat(100)).is_none());
    assert!(parse(&format!("{}a{}", "( ".repeat(20), " )".repeat(20))).is_some());
    assert!(began.elapsed() < std::time::Duration::from_secs(20), "{:?}", began.elapsed());
}
