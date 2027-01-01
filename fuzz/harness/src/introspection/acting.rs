//! Metaprograms that act on what they read: they add source while messages arrive, rewrite a
//! body, move a statement from one procedure into another, and read several workspaces at once.
//! Programs may also insert the `Code` of another procedure's statement. What the built programs
//! compute says whether each change took effect.

use std::fmt::Write as _;

use super::check::{Differences, listing};
use super::export::{Files, run};

/// A metaprogram and the lines it should print, in any order.
pub struct Acting {
    pub files: Files,
    pub expected: Vec<String>,
}

/// The metaprogram `data` asks for: one to three workspaces, and in each some of the changes.
pub fn program(data: &[u8]) -> Acting {
    let mut at = 0;
    let mut below = |n: usize| {
        let byte = data.get(at).copied().unwrap_or(0);
        at += 1;
        usize::from(byte) % n
    };
    let workspaces = 1 + below(3);
    let mut setup = String::new();
    let mut handlers = String::new();
    let mut expected = Vec::new();

    for w in 0..workspaces {
        let (start, step, rewritten, added) =
            (1 + below(50), 1 + below(50), below(100), below(100));
        let rewrite = below(2) == 1;
        let copy = below(2) == 1;
        let add = below(2) == 1;
        // A statement of one procedure, as `Code`, inserted into another.
        let borrowed = (below(2) == 1).then(|| 1 + below(50));
        let mut borrowing = String::new();

        if let Some(amount) = borrowed {
            let _ = write!(
                borrowing,
                " taken_{w}: int; donor_{w} :: () {{ taken_{w} += {amount}; }} \
                 take_{w} :: () -> Code {{ \
                 header := cast(*Code_Procedure_Header) compiler_get_nodes(code_of(donor_{w})); \
                 return compiler_get_code(header.body_or_null.block.statements[0]); }} \
                 user_{w} :: () -> int {{ donor_{w}(); taken_{w} = 1; #insert,scope() #run take_{w}(); \
                 return taken_{w}; }} #run print(\\\"I{w} %\\\\n\\\", user_{w}()); #import \\\"Compiler\\\";"
            );
            expected.push(format!("I{w} {}", 1 + amount));
        }

        // `#run` waits until the changes are in: they are added with it.
        let _ = write!(
            setup,
            "    workspaces[{w}] = make(\"W{w}\");
    add_build_string(\"#import \\\"Basic\\\"; total_{w}: int; source_{w} :: () {{ total_{w} += {step}; }} \
             target_{w} :: () -> int {{ total_{w} = {start}; return total_{w}; }} main :: () {{ source_{w}(); target_{w}(); }}{borrowing}\", workspaces[{w}]);
"
        );

        let mut value = start;
        let mut edit = String::new();

        if rewrite {
            // The number `target` starts from.
            value = rewritten;
            let _ = write!(
                edit,
                "
                    first := cast(*Code_Binary_Operator) body.block.statements[0];
                    literal := cast(*Code_Literal) first.right;
                    literal._s64 = {rewritten};"
            );
        }

        if copy {
            // The statement of `source`, put between the two of `target`.
            value += step;
            edit.push_str(
                "
                    statements: [..] *Code_Node;
                    array_add(*statements, body.block.statements[0]);
                    array_add(*statements, sources[w].block.statements[0]);
                    array_add(*statements, body.block.statements[1]);
                    body.block.statements = statements;",
            );
        }

        let change = if rewrite || copy {
            format!("{edit}\n                    compiler_modify_procedure(workspaces[{w}], body);")
        } else {
            String::new()
        };
        let mut addition = String::new();

        if add {
            let _ = write!(
                addition,
                "
                    add_build_string(\"added_{w} :: () -> int {{ return {added}; }} #run print(\\\"A{w} %\\\\n\\\", added_{w}());\", workspaces[{w}]);"
            );
            expected.push(format!("A{w} {added}"));
            // The added procedure is reported like any other, in its own workspace.
            expected.push(format!("D{w} added_{w} {added}"));
        }

        let _ = write!(
            handlers,
            "
                if w == {w} && body.header.name == \"target_{w}\" && !changed[{w}] {{
                    changed[{w}] = true;{change}
                    add_build_string(\"#run print(\\\"R{w} %\\\\n\\\", target_{w}());\", workspaces[{w}]);{addition}
                }}"
        );
        expected.push(format!("R{w} {value}"));
        expected.push(format!("done {w}"));
    }

    let main = format!(
        "#import \"Basic\";
#import \"Compiler\";

COUNT :: {workspaces};

make :: (name: string) -> Workspace {{
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    return w;
}}

#run {{
    workspaces: [COUNT] Workspace;
    changed: [COUNT] bool;
    sources: [COUNT] *Code_Procedure_Body;
{setup}
    left := COUNT;

    while left > 0 {{
        message := compiler_wait_for_message();

        if !message break;

        w := -1;
        for workspaces if it == message.workspace w = it_index;
        assert(w >= 0, \"a message of a workspace nobody made\");

        if message.kind == {{
        case .TYPECHECKED;
            checked := cast(*Message_Typechecked) message;

            for checked.procedure_bodies {{
                body := it.expression;
                name := body.header.name;

                // Every procedure of a workspace carries its number.
                if begins_with(name, \"source_\") || begins_with(name, \"target_\") || begins_with(name, \"added_\") {{
                    if name[name.count - 1] != #char \"0\" + w  print(\"body of % reported to workspace %\\n\", name, w);
                }}

                if name == tprint(\"source_%\", w) sources[w] = body;

                if name == tprint(\"added_%\", w) {{
                    statement := cast(*Code_Return) body.block.statements[0];
                    literal := cast(*Code_Literal) statement.arguments_unsorted[0].expression;
                    print(\"D% % %\\n\", w, name, literal._s64);
                }}
            }}

            for checked.procedure_bodies {{
                body := it.expression;{handlers}
            }}

        case .COMPLETE;
            if (cast(*Message_Complete) message).error_code == .NONE print(\"done %\\n\", w);
            left -= 1;
        }}
    }}

    for workspaces compiler_end_intercept(it);
}}

main :: () {{}}
#import \"String\";
"
    );

    Acting {
        files: Files::from([("main.jai".to_string(), main)]),
        expected,
    }
}

/// Run the metaprogram for `data` and compare what it prints with what its changes should give.
pub fn check(data: &[u8]) -> Differences {
    let acting = program(data);
    let mut out = Differences::default();
    let ran = run(&acting.files);
    let mut got: Vec<&str> = ran.stdout.lines().collect();
    let mut expected: Vec<&str> = acting.expected.iter().map(String::as_str).collect();
    got.sort_unstable();
    expected.sort_unstable();

    if !ran.ok() || got != expected {
        out.add("acting.output", || {
            format!(
                "acting.output: expected {expected:?}, the metaprogram printed {got:?} {}\n{}",
                ran.errors,
                listing(&acting.files)
            )
        });
    }

    out
}
