//! Kotlin parser plugin, full-parse mode.
//!
//! The grammar is fwcd/tree-sitter-kotlin, vendored under `patches/`. `project` turns its tree
//! into the names and the shape that the engine knows.

use intentumdiff_plugin_sdk::{
    cst::CstNode, hash::HashOptions, ts_convert::convert_semantic_classed_with,
};

mod project;
mod syntax;

wit_bindgen::generate!({
    path: "wit/plugin.wit",
    world: "parser-plugin",
});

use crate::exports::intentdiff::plugin::parser::ExamplePair;
use crate::exports::intentdiff::plugin::parser::Guest;
use crate::exports::intentdiff::plugin::parser::LanguageInfoRecord;
use crate::exports::intentdiff::plugin::parser::ParserMode;

const PLUGIN_METADATA: &str = include_str!("../plugin_metadata.info");

fn language_info_for(ids: Vec<String>) -> Vec<LanguageInfoRecord> {
    let metadata = intentumdiff_plugin_sdk::metadata::parse_plugin_metadata(PLUGIN_METADATA);
    ids.into_iter()
        .map(|language_id| {
            let info = metadata.language_or_default(&language_id);
            LanguageInfoRecord {
                language_id: info.language_id,
                language_name: info.language_name,
                language_short_name: info.language_short_name,
                monaco_language: info.monaco_language,
                default_filename: info.default_filename,
                language_file_extensions: info.language_file_extensions,
                author: metadata.author().to_string(),
                plugin_version: metadata.plugin_version().to_string(),
                last_updated: metadata.last_updated().to_string(),
            }
        })
        .collect()
}

struct KotlinParser;

fn error_envelope(message: &str) -> String {
    serde_json::json!({ "error": message }).to_string()
}

fn parse_source(source: &str) -> Result<CstNode, String> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_kotlin::LANGUAGE.into())
        .map_err(|_| "Failed to load kotlin grammar".to_string())?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| "Parse failed".to_string())?;
    Ok(project::project(tree.root_node(), source))
}

fn process_impl(source: &str) -> String {
    let root = match parse_source(source) {
        Ok(root) => root,
        Err(error) => return error_envelope(&error),
    };
    let mut memo = std::collections::HashMap::new();
    let tree = convert_semantic_classed_with(
        &root,
        "0",
        None,
        &mut memo,
        &|_| false,
        &|_| true,
        &is_class_like,
        &is_method_like,
        &|node| node.text_or_empty().to_string(),
        &HashOptions::IDENTITY,
    );
    let json = tree.as_ref().map(serde_json::to_string);
    // An instance reads one or two files and is then dropped by the host. Freeing the trees piece by
    // piece before that costs fuel and gives nothing back.
    std::mem::forget((root, memo, tree));
    match json {
        Some(Ok(json)) => json,
        Some(Err(error)) => error_envelope(&format!("Serialisation error: {error}")),
        None => error_envelope("Empty semantic tree"),
    }
}

/// A member of one of these knows the name of its class.
fn is_class_like(node_type: &str) -> bool {
    matches!(
        node_type,
        "class_declaration" | "interface_declaration" | "enum_declaration" | "object_declaration"
    )
}

fn is_method_like(node_type: &str) -> bool {
    matches!(
        node_type,
        "function_declaration" | "constructor_declaration"
    )
}

impl Guest for KotlinParser {
    fn get_parser_mode() -> ParserMode {
        ParserMode::FullParse
    }
    fn grammar_id() -> String {
        "kotlin".to_string()
    }
    fn detect_language(filename: String, _content: String) -> String {
        let lower = filename.to_lowercase();
        if lower.ends_with(".kt") || lower.ends_with(".kts") {
            "kotlin".to_string()
        } else {
            String::new()
        }
    }
    fn preprocess_source(source: String) -> String {
        source
    }
    fn example(_language: String) -> ExamplePair {
        ExamplePair {
            old: "fun greet(name: String) {\n    println(\"Hello, \" + name)\n}\n\nfun add(a: Int, b: Int): Int {\n    return a + b\n}\n".to_string(),
            new: "fun greet(name: String) {\n    println(\"Hello, $name!\")\n}\n\nfun add(x: Int, y: Int): Int = x + y\n\nfun multiply(x: Int, y: Int): Int = x * y\n".to_string(),
        }
    }
    fn process(input: String, _language: String, _filename: String) -> String {
        process_impl(&input)
    }
    fn trivia_node_types() -> Vec<String> {
        Vec::new()
    }
    fn language_ids() -> Vec<String> {
        vec!["kotlin".to_string()]
    }
    fn language_info() -> Vec<LanguageInfoRecord> {
        language_info_for(Self::language_ids())
    }
    fn priority() -> i32 {
        0
    }
}

export!(KotlinParser);

#[cfg(test)]
mod tests {
    use super::*;

    fn compliance_process(source: &str) -> String {
        KotlinParser::process(source.to_string(), "kotlin".to_string(), String::new())
    }

    fn compliance_detect(filename: &str, content: &str) -> String {
        KotlinParser::detect_language(filename.to_string(), content.to_string())
    }

    intentumdiff_plugin_sdk::plugin_compliance_tests! {
        process: compliance_process,
        detect_fn: compliance_detect,
        detect_cases: [
            ("example.kt", "", "kotlin"),
            ("example.kts", "", "kotlin"),
            ("notes.unrecognised-extension", "", ""),
        ],
        grammar_id: "kotlin",
        language_ids: ["kotlin"],
        samples: [
            &KotlinParser::example("kotlin".to_string()).old,
            &KotlinParser::example("kotlin".to_string()).new,
        ],
        exported_grammar_id: KotlinParser::grammar_id,
        exported_language_ids: KotlinParser::language_ids,
    }
    use crate::exports::intentdiff::plugin::parser::Guest;
    use intentumdiff_plugin_sdk::testing as t;

    #[test]
    fn grammar_id_nonempty() {
        assert!(!KotlinParser::grammar_id().is_empty());
    }

    #[test]
    fn parser_mode_is_full_parse() {
        assert!(matches!(
            KotlinParser::get_parser_mode(),
            ParserMode::FullParse
        ));
    }

    #[test]
    fn language_ids_contain_grammar_id() {
        assert!(KotlinParser::language_ids().contains(&KotlinParser::grammar_id()));
    }

    #[test]
    fn detect_language_known_ext() {
        assert_eq!(
            KotlinParser::detect_language("test.kt".to_string(), "".to_string()),
            "kotlin"
        );
    }

    #[test]
    fn detect_language_unknown_ext() {
        assert_eq!(
            KotlinParser::detect_language("test.xyz_notareal_ext_9z8y".to_string(), "".to_string()),
            ""
        );
    }

    #[test]
    fn process_impl_empty_returns_valid_json() {
        t::assert_valid_json(&process_impl(""), "process(empty)");
    }

    #[test]
    fn process_impl_whitespace_returns_valid_json() {
        t::assert_valid_json(&process_impl("   \n  "), "process(whitespace)");
    }

    #[test]
    fn playground_example_produces_functions() {
        let example = <KotlinParser as Guest>::example("kotlin".to_string());
        let out = process_impl(&example.new);
        t::assert_valid_json(&out, "kotlin example");
        t::assert_no_error(&out, "kotlin example");
        assert!(out.contains("function_declaration"));
        assert!(out.contains("multiply"));
    }

    /// (node_type, label, start_line, start_col, end_line, end_col) of every node, pre-order.
    fn facts(source: &str) -> Vec<(String, String, u64, u64, u64, u64)> {
        fn walk(v: &serde_json::Value, out: &mut Vec<(String, String, u64, u64, u64, u64)>) {
            let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
            let n = |k: &str| v["position"][k].as_u64().unwrap_or(u64::MAX);
            out.push((
                s("node_type"),
                s("label"),
                n("start_line"),
                n("start_col"),
                n("end_line"),
                n("end_col"),
            ));
            if let Some(children) = v["children"].as_array() {
                for c in children {
                    walk(c, out);
                }
            }
        }
        let out = process_impl(source);
        t::assert_valid_json(&out, "kotlin facts");
        t::assert_no_error(&out, "kotlin facts");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let mut acc = Vec::new();
        walk(&v, &mut acc);
        acc
    }

    /// Position-free payload: (node_type, label) pairs.
    fn payload(source: &str) -> Vec<(String, String)> {
        facts(source)
            .into_iter()
            .map(|(ty, label, ..)| (ty, label))
            .collect()
    }

    fn find<'a>(
        facts: &'a [(String, String, u64, u64, u64, u64)],
        label: &str,
    ) -> &'a (String, String, u64, u64, u64, u64) {
        facts
            .iter()
            .find(|f| f.1 == label)
            .unwrap_or_else(|| panic!("no node labelled {label:?} in {facts:?}"))
    }

    /// Position-free text of a subtree that the engine compares.
    fn differ(old: &str, new: &str) {
        assert_ne!(
            payload(old),
            payload(new),
            "{old:?} and {new:?} read the same"
        );
    }

    // ---- kotlin-parser#4: body statements on the closing-brace row ----

    #[test]
    fn closing_row_body_statement_is_retained_issue_4() {
        let old = "fun f(): Int {\n  return 1 }\n";
        let new = "fun f(): Int {\n  return 2 }\n";
        let o = facts(old);
        let n = facts(new);
        for (f, value) in [(&o, "1"), (&n, "2")] {
            assert_eq!(
                find(f, "return_statement"),
                &(
                    "return_statement".into(),
                    "return_statement".into(),
                    1,
                    2,
                    1,
                    10
                )
            );
            assert_eq!(
                find(f, value),
                &("integer_literal".into(), value.into(), 1, 9, 1, 10)
            );
        }
        assert_ne!(payload(old), payload(new));
    }

    #[test]
    fn closing_brace_on_own_line_adds_no_extra_node() {
        let expected: Vec<(String, String)> = [
            ("source_file", "source_file"),
            ("function_declaration", "f"),
            ("identifier", "f"),
            ("formal_parameters", "formal_parameters"),
            ("type_annotation", "Int"),
            ("type_identifier", "Int"),
            ("function_body", "function_body"),
            ("return_statement", "return_statement"),
            ("integer_literal", "1"),
        ]
        .map(|(ty, label)| (ty.to_string(), label.to_string()))
        .to_vec();
        assert_eq!(payload("fun f(): Int {\n  return 1\n}\n"), expected);
        assert_eq!(payload("fun f(): Int {\n  return 1 }\n"), expected);
    }

    #[test]
    fn closing_row_quoted_delimiters_are_retained() {
        for text in ["\"}\"", "\"// x /* y\""] {
            let f = facts(&format!("fun f(): String {{\n  return {text} }}\n"));
            assert_eq!(find(&f, text).0, "string_literal");
        }
        differ(
            "fun f(): String {\n  return \"}\" }\n",
            "fun f(): String {\n  return \"{\" }\n",
        );
    }

    #[test]
    fn closing_row_nested_member_and_trailing_tokens_are_retained() {
        let o = facts("class A {\n  fun g() = 1 }\n");
        assert_eq!(find(&o, "g").0, "function_declaration");
        assert_eq!(find(&o, "1").0, "integer_literal");
        let o = facts("fun f() {\n  g() }; h()\n");
        assert_eq!(find(&o, "g").0, "method_invocation");
        assert_eq!(find(&o, "h").0, "method_invocation");
    }

    #[test]
    fn closing_row_whitespace_only_change_is_layout() {
        assert_eq!(
            payload("fun f(): Int {\n  return 1 }\n"),
            payload("fun f(): Int {\n      return 1    }\n")
        );
    }

    // ---- kotlin-parser#5: ordinary comments are trivia ----

    #[test]
    fn ordinary_line_comment_is_not_an_expression_issue_5() {
        let old = "fun answer(): Int = 1\n";
        let new = "// Ordinary comment\nfun answer(): Int = 1\n";
        assert_eq!(payload(old), payload(new));
        let n = facts(new);
        assert!(!n.iter().any(|f| f.1.contains("Ordinary")), "{n:?}");
        // The declaration keeps its real source row (row 1, 0-based).
        assert_eq!(find(&n, "answer").2, 1);
    }

    #[test]
    fn trailing_block_and_kdoc_comments_are_trivia() {
        let base = payload("fun f(): Int {\n  return 1\n}\n");
        for src in [
            "fun f(): Int { // c\n  return 1 // trailing\n}\n",
            "/** KDoc */\nfun f(): Int {\n  return 1\n}\n",
            "/* outer /* nested } */ still comment { */\nfun f(): Int {\n  return 1\n}\n",
            "fun f(): Int {\n  // }\n  return 1\n}\n",
            "fun f(): Int {\n  return /* é */ 1\n}\n",
        ] {
            assert_eq!(payload(src), base, "source: {src:?}");
        }
    }

    #[test]
    fn comments_do_not_move_rows_or_byte_columns() {
        // "é" is two bytes, so `fun` starts at byte column 9.
        let src = "/* é */ fun a() = 1\n";
        let f = facts(src);
        let a = find(&f, "a");
        assert_eq!((a.2, a.3, a.4, a.5), (0, 9, 0, src.trim_end().len() as u64));
    }

    #[test]
    fn meaningful_edit_next_to_comment_still_changes() {
        differ(
            "// c\nfun answer(): Int = 1\n",
            "// c\nfun answer(): Int = 2\n",
        );
    }

    #[test]
    fn comment_markers_inside_strings_are_kept() {
        let f = facts("val url = \"http://x\"\nfun s(): String = \"/* a */\"\n");
        assert!(f.iter().any(|x| x.1 == "\"/* a */\""), "{f:?}");
        assert!(f.iter().any(|x| x.1 == "\"http://x\""), "{f:?}");
        differ(
            "fun s(): String = \"a // b\"\n",
            "fun s(): String = \"a // c\"\n",
        );
    }

    // ---- PR #6 review: nested string literals inside templates ----

    /// `source` with a real comment after it reads the same, and the text in it is not one.
    fn keeps_all_but_the_last_comment(source: &str, inside: &str) {
        assert_eq!(payload(source), payload(&format!("{source} // c")));
        assert!(
            payload(source)
                .iter()
                .any(|(_, label)| label.contains(inside)),
            "{inside} in {source}"
        );
    }

    #[test]
    fn nested_string_in_template_keeps_outer_string_open() {
        // `"${"http://a"}"`: the inner quote must not close the outer string,
        // so `//a` is string content, not a line comment.
        differ(
            "fun f() = \"${\"http://a\"}\"\n",
            "fun f() = \"${\"http://b\"}\"\n",
        );
        keeps_all_but_the_last_comment(
            "fun f(m: Map<String, String>) = \"a ${m[\"k\"]} // b\"",
            "// b",
        );
        keeps_all_but_the_last_comment("val s = \"${\"x\"}\"", "\"x\"");
    }

    #[test]
    fn nested_braces_and_strings_inside_template() {
        keeps_all_but_the_last_comment(
            "val s = \"${listOf(1).map { \"}\" + \"/*\" }.size} // x\"",
            "// x",
        );
        // Deeper nesting: string in template in string in template.
        keeps_all_but_the_last_comment("val s = \"${\"${\"//\"}\"}\"", "\"//\"");
    }

    #[test]
    fn raw_string_templates_and_escapes() {
        keeps_all_but_the_last_comment(
            "val s = \"\"\"a ${\"\"\"//x\"\"\"} ${m[\"k\"]} // y\"\"\"",
            "// y",
        );
        // Raw strings have no escapes; `\` before the closing quotes is content.
        keeps_all_but_the_last_comment("val s = \"\"\"\\\"\"\"", "\\");
        // Escaped `\$` and `\"` do not open templates / close the string.
        keeps_all_but_the_last_comment("val s = \"\\${ \\\" // x\"", "// x");
        // Character literals containing quotes.
        keeps_all_but_the_last_comment("val c = '\"'", "'\"'");
        keeps_all_but_the_last_comment("val d = '\\''", "'\\''");
    }

    #[test]
    fn braces_inside_template_strings_do_not_close_blocks() {
        // `"${"}"}"` holds a `}` inside a nested string; the block must not end there.
        let f = facts("fun f(): String {\n  val s = \"${\"}\"}\"\n  return s\n}\nfun g() = 1\n");
        assert_eq!(find(&f, "return_statement").2, 2, "{f:?}");
        assert_eq!(
            f.iter().filter(|x| x.0 == "function_declaration").count(),
            2,
            "{f:?}"
        );
        // Braces inside a multi-line raw string are not structural either.
        let f =
            facts("fun f(): String {\n  val s = \"\"\"\n}\n\"\"\"\n  return s\n}\nfun g() = 1\n");
        let decl = f
            .iter()
            .find(|x| x.0 == "function_declaration" && x.1 == "f")
            .unwrap();
        assert_eq!(decl.4, 5, "{f:?}");
        assert_eq!(
            f.iter().filter(|x| x.0 == "function_declaration").count(),
            2
        );
    }

    #[test]
    fn closing_row_template_with_nested_string_is_retained() {
        let old = "fun f(): String {\n  return \"${\"}\"}\" }\n";
        assert!(payload(old).iter().any(|x| x.1 == "\"${\"}\"}\""));
        differ(old, "fun f(): String {\n  return \"${\"{\"}\" }\n");
    }

    // ---- PR #6 review: structural braces on the closing row ----

    #[test]
    fn joined_closing_braces_add_no_statement() {
        let split = "class A {\n  fun f() {\n    println(1)\n  }\n}\n";
        let joined = "class A {\n  fun f() {\n    println(1)\n  } }\n";
        assert_eq!(payload(split), payload(joined));
        assert!(!payload(joined).iter().any(|x| x.1.contains('}')));
        // A pure closing-brace row inside the body is structural too.
        let split = "class A {\n  fun f() {\n    if (x) {\n      g()\n    }\n  }\n  val y = 1\n}\n";
        let joined = "class A {\n  fun f() {\n    if (x) {\n      g()\n    } }\n  val y = 1\n}\n";
        assert_eq!(payload(split), payload(joined));
        // Closing-row body tokens are still retained alongside joined braces.
        let p = payload("class A {\n  fun f() {\n    g() } }\n");
        assert!(
            p.contains(&("method_invocation".into(), "g".into())),
            "{p:?}"
        );
    }

    #[test]
    fn truncated_literals_and_templates_never_panic() {
        let src = "class A {\n  val s = \"a ${m[\"k\"]} \\${ \\\" b\"\n  val r = \"\"\"x ${\"\"\"}\"\"\"} é \"\"\"\n  val c = '\\''\n  fun f() { g(\"${ {\"}\"} }\") } /* /* é */ */ }\n}\n";
        for (end, _) in src.char_indices() {
            t::assert_valid_json(&process_impl(&src[..end]), "truncated kotlin");
        }
    }

    #[test]
    fn output_is_deterministic() {
        let src = "// c\nclass A {\n  fun g() = 1 }\n";
        assert_eq!(process_impl(src), process_impl(src));
    }

    // ---- A real grammar ----

    /// Each edit changes one word or operator. The line scanner had no nodes for most of them.
    #[test]
    fn a_word_or_operator_that_changes_is_in_a_label() {
        for (old, new) in [
            ("val a = 1", "var a = 1"),
            ("val a: Int = b", "val a: Long = b"),
            ("val a: Int = b", "val a: Int? = b"),
            ("val a: List<Int> = b", "val a: List<out Int> = b"),
            ("fun f(a: Int) {}", "fun f(vararg a: Int) {}"),
            ("fun f(a: Int = 1) {}", "fun f(a: Int = 2) {}"),
            ("private fun f() {}", "internal fun f() {}"),
            ("fun f() { return true }", "fun f() { return false }"),
            (
                "fun f() { if (a) { return b } }",
                "fun f() { if (a) { return@g b } }",
            ),
            ("val a = b?.c", "val a = b.c"),
            ("val a = b!!", "val a = b"),
            ("val a = b as C", "val a = b as? C"),
            ("val a = b is C", "val a = b !is C"),
            ("val a = b in c", "val a = b !in c"),
            ("val a = b == c", "val a = b === c"),
            ("val a = b < c", "val a = b <= c"),
            ("val a = b..c", "val a = b..<c"),
            ("val a = b to c", "val a = b until c"),
            ("val a = b ?: c", "val a = b + c"),
            ("val a = ::b", "val a = ::c"),
            ("val a = f(b = 1)", "val a = f(c = 1)"),
            ("val a = f(*b)", "val a = f(b)"),
            ("val a = \"x $b\"", "val a = \"x $c\""),
            ("val a = 1L", "val a = 1"),
            ("fun f() { a += 1 }", "fun f() { a -= 1 }"),
            ("fun f() { a!!.b = 1 }", "fun f() { a.b = 1 }"),
            ("fun f() { break }", "fun f() { continue }"),
            ("interface A", "fun interface A"),
            ("class A", "interface A"),
            ("class A : B(), C", "class A : B(), D"),
            ("class A(val b: Int)", "class A(b: Int)"),
            ("val a get() = 1", "val a get() = 2"),
            ("val a by lazy { 1 }", "val a by lazy { 2 }"),
            ("import a.b", "import a.c"),
            ("import a.b", "import a.b.*"),
            ("import a.b", "import a.b as c"),
            ("@file:A package b", "@file:C package b"),
            ("fun <T : A> f() {}", "fun <T : B> f() {}"),
            ("fun <T> f() where T : A {}", "fun <T> f() where T : B {}"),
        ] {
            differ(old, new);
        }
    }

    /// Kotlin with a declared type, a local and a parameter: the names that the engine looks for.
    #[test]
    fn declarations_have_types_and_names() {
        let p = payload("fun f(a: Int, b: String? = null): List<Int> {\n  val c: Int = a\n}\n");
        for (ty, label) in [
            ("formal_parameter", "a"),
            ("nullable_type", "String?"),
            ("null_literal", "null"),
            ("generic_type", "List<Int>"),
            ("local_variable_declaration", "c"),
            ("variable_declarator", "c"),
            ("type_annotation", "Int"),
        ] {
            assert!(
                p.contains(&(ty.into(), label.into())),
                "{ty} {label}: {p:?}"
            );
        }
    }

    #[test]
    fn layout_changes_no_label() {
        for (old, new) in [
            (
                "val a: Map<Int, Int> = f(b, c)",
                "val a: Map<Int,Int>  =  f(b,\n    c)",
            ),
            ("val a = \"${f(b, c)}\"", "val a = \"${f( b,\n    c )}\""),
            (
                "fun f() { a.b().c() }",
                "fun f() {\n    a\n        .b()\n        .c()\n}",
            ),
        ] {
            assert_eq!(payload(old), payload(new), "{old:?} and {new:?}");
        }
    }

    /// What is too deep is one label. It must not run two operators together.
    #[test]
    fn a_cut_tree_keeps_its_operators_apart() {
        let nested = |inner: &str| format!("val x = {}{inner}{}\n", "(".repeat(70), ")".repeat(70));
        differ(&nested("a + ++b"), &nested("a++ + b"));
        differ("val x: A = y as B<c>\n", "val x: A = y as B<d>\n");
    }

    /// The grammar gives the type `dynamic` no name.
    #[test]
    fn the_type_dynamic_is_a_type() {
        differ("val a: dynamic = 1\n", "val a = 1\n");
        differ("val a = { b: dynamic -> c }\n", "val a = { b -> c }\n");
        differ("for (a: dynamic in b) {}\n", "for (a in b) {}\n");
        differ("val a: (B) -> dynamic = c\n", "val a: (B) -> D = c\n");
        let f = payload("fun f(): dynamic = 1\n");
        assert!(
            f.contains(&("type_annotation".into(), "dynamic".into())),
            "{f:?}"
        );
    }

    /// The engine reviews what is outside of the `ERROR` nodes, and never calls such a file equivalent.
    #[test]
    fn what_cannot_be_read_is_an_error_node_beside_the_rest() {
        fn collect(n: &serde_json::Value, out: &mut Vec<(String, String)>) {
            let text = |key: &str| n[key].as_str().unwrap_or_default().to_string();
            out.push((text("node_type"), text("label")));
            for child in n["children"].as_array().into_iter().flatten() {
                collect(child, out);
            }
        }
        let nodes = |src: &str| {
            let value: serde_json::Value = serde_json::from_str(&process_impl(src)).unwrap();
            assert!(value.get("error").is_none(), "{value}");
            let mut out = Vec::new();
            collect(&value, &mut out);
            out
        };
        let errors = |src: &str| nodes(src).iter().filter(|n| n.0 == "ERROR").count();
        let source = "fun first(a: Int): Int {\n    return a\n}\nclass Box(val n: Int) : Base() {\n    fun middle(a: Int) = if (a > 0) a + 1 else \"x ${a.b}\"\n}\nfun last() {\n    listOf(1).map { it * 2 }\n}\n";
        assert_eq!(errors(source), 0);

        let broken = nodes(&source.replace("a + 1", "a + ) 1"));
        assert!(broken.iter().any(|n| n.0 == "ERROR"), "{broken:?}");
        for name in ["first", "last"] {
            assert!(broken.iter().any(|n| n.1 == name), "{name}: {broken:?}");
        }

        // Wherever the grammar fails, also in a part that the tree does not keep as it is.
        for (at, _) in source.char_indices() {
            for text in [
                source[..at].to_string(),
                format!("{} ) {}", &source[..at], &source[at..]),
                format!("{} = {}", &source[..at], &source[at..]),
            ] {
                let mut parser = tree_sitter::Parser::new();
                parser
                    .set_language(&tree_sitter_kotlin::LANGUAGE.into())
                    .unwrap();
                if parser.parse(&text, None).unwrap().root_node().has_error() {
                    assert!(errors(&text) > 0, "{text}");
                }
            }
        }
    }

    /// The host reads 128 levels of JSON.
    #[test]
    fn a_deep_tree_is_cut_and_keeps_its_tokens() {
        let nested =
            |inner: &str| format!("val a = {}{inner}{}\n", "(".repeat(300), ")".repeat(300));
        let out = process_impl(&nested("b"));
        let (mut depth, mut deepest) = (0usize, 0usize);
        for byte in out.bytes() {
            match byte {
                b'{' | b'[' => depth += 1,
                b'}' | b']' => depth -= 1,
                _ => {}
            }
            deepest = deepest.max(depth);
        }
        assert!(deepest <= 128, "{deepest}");
        differ(&nested("b"), &nested("c"));
        assert_eq!(payload(&nested("b")), payload(&nested(" /* x */ b ")));
    }
}
