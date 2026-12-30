//! The tree of fwcd/tree-sitter-kotlin, in the names and the shape that the engine knows.
//!
//! Every word and operator of the source must end up in a label, in a node kind, or outside every
//! node: the engine compares the text that no node covers.

use crate::syntax::{append, extend, leaf, mark_errors, over, Syntax, MAX_NODE_DEPTH};
use intentumdiff_plugin_sdk::cst::CstNode;
use tree_sitter::Node;

/// Comments.
const TRIVIA: &[&str] = &["line_comment", "multiline_comment"];

const ATOMS: &[&str] = &["string_literal", "character_literal"];

/// Expressions that are named after their operator. The grammar has a kind for each level of
/// precedence. The engine knows `binary_expression`, and an `operator` leaf says which one it is.
const BINARY_KINDS: &[&str] = &[
    "additive_expression",
    "check_expression",
    "comparison_expression",
    "conjunction_expression",
    "disjunction_expression",
    "elvis_expression",
    "equality_expression",
    "infix_expression",
    "multiplicative_expression",
    "range_expression",
];

const TYPE_KINDS: &[&str] = &[
    "dynamic",
    "function_type",
    "not_nullable_type",
    "nullable_type",
    "parenthesized_type",
    "parenthesized_user_type",
    "user_type",
];

/// Kinds that stand for their children.
const TRANSPARENT: &[&str] = &[
    "annotated_lambda",
    "import_list",
    "interpolated_expression",
    "type_projection",
];

/// Unnamed tokens that say no more than the kind of their node does.
const IMPLIED: &[&str] = &[
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "<",
    ">",
    ",",
    ";",
    ".",
    ":",
    "->",
    "=",
    "@",
    "class",
    "interface",
    "enum",
    "object",
    "companion",
    "fun",
    "constructor",
    "init",
    "typealias",
    "if",
    "when",
    "while",
    "do",
    "for",
    "try",
    "catch",
    "finally",
    "by",
    "where",
    "get",
    "set",
    "this",
    "super",
];

/// Statements that are not an expression with a statement around it.
const STATEMENT_KINDS: &[&str] = &[
    "ERROR",
    "annotated_expression",
    "anonymous_initializer",
    "class_declaration",
    "do_while_statement",
    "for_statement",
    "function_declaration",
    "getter",
    "if_expression",
    "import_list",
    "jump_expression",
    "label",
    "object_declaration",
    "property_declaration",
    "setter",
    "try_expression",
    "type_alias",
    "when_expression",
    "while_statement",
];

/// The projected tree. What the grammar could not read is in `ERROR` nodes.
pub fn project(root: Node<'_>, source: &str) -> CstNode {
    let projection = Projection {
        syntax: Syntax {
            source,
            trivia: TRIVIA,
            atoms: ATOMS,
        },
    };
    let kind = if root.is_error() {
        "ERROR"
    } else {
        "source_file"
    };
    let mut out = over(kind, kind, root, root);
    // The root spans the whole source, also the blank lines and comments around the code.
    (out.start_line, out.start_col) = (0, 0);
    out.end_line = source.matches('\n').count() as u32;
    out.end_col = source.rsplit('\n').next().map_or(0, str::len) as u32;
    projection.statements(root, 1, &mut out.children);
    mark_errors(root, &mut out);
    out
}

struct Projection<'a> {
    syntax: Syntax<'a>,
}

/// The grammar gives the type `dynamic` no name, although it is one of the types.
fn is_part(node: &Node<'_>) -> bool {
    node.is_named() || node.kind() == "dynamic"
}

impl Projection<'_> {
    fn children<'t>(&self, node: Node<'t>) -> Vec<Node<'t>> {
        self.syntax.children(node)
    }

    fn compact(&self, node: Node<'_>) -> String {
        self.syntax.compact(node)
    }

    fn child<'t>(&self, node: Node<'t>, kind: &str) -> Option<Node<'t>> {
        self.syntax.child(node, kind)
    }

    fn has_token(&self, node: Node<'_>, token: &str) -> bool {
        self.child(node, token).is_some_and(|c| !c.is_named())
    }

    /// Whether an unnamed token says no more than the node it is in.
    fn is_implied(&self, token: Node<'_>) -> bool {
        // Lazy: finding a parent walks down from the root.
        let parent = || token.parent().map_or("", |parent| parent.kind());
        match token.kind() {
            "in" => parent() == "for_statement",
            "else" => parent() == "if_expression",
            "val" => parent() == "when_subject",
            "fun" => parent() != "class_declaration",
            kind => IMPLIED.contains(&kind),
        }
    }

    /// Everything below `node`.
    fn all(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        self.each(&self.children(node), depth, out);
    }

    fn each(&self, nodes: &[Node<'_>], depth: usize, out: &mut Vec<CstNode>) {
        let mut operator: Option<(Node<'_>, Node<'_>, String)> = None;
        for &child in nodes {
            // `!` and `is` are two tokens and one operator.
            if child.kind() == "fun" && !self.is_implied(child) {
                // `fun interface`
                out.push(leaf("modifiers", "fun", child));
                continue;
            }
            if !is_part(&child) && !self.is_implied(child) {
                let text = self.syntax.text(child);
                operator = Some(match operator.take() {
                    None => (child, child, text.to_string()),
                    Some((from, _, before)) => (from, child, before + text),
                });
                continue;
            }
            if let Some((from, to, text)) = operator.take() {
                out.push(over("operator", text, from, to));
            }
            if is_part(&child) {
                self.node(child, depth, out);
            }
        }
        if let Some((from, to, text)) = operator {
            out.push(over("operator", text, from, to));
        }
    }

    /// The statements under `node`, which holds them itself.
    fn statements(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        for child in self.children(node) {
            let kind = child.kind();
            if !child.is_named() {
                continue;
            }
            // Accessors stand after their property, not in it.
            if matches!(kind, "getter" | "setter")
                && out
                    .last()
                    .is_some_and(|p| p.node_type.ends_with("_declaration"))
            {
                if let Some(property) = out.last_mut() {
                    extend(property, child);
                    self.node(child, depth + 1, &mut property.children);
                    continue;
                }
            }
            if STATEMENT_KINDS.contains(&kind)
                || TRANSPARENT.contains(&kind)
                || matches!(
                    kind,
                    "statements"
                        | "package_header"
                        | "file_annotation"
                        | "annotation"
                        | "shebang_line"
                )
            {
                self.node(child, depth, out);
            } else {
                let mut statement = leaf("expression_statement", "expression_statement", child);
                self.node(child, depth + 1, &mut statement.children);
                out.push(statement);
            }
        }
    }

    /// `{ ... }` or one statement without braces. The body of a function is one kind of node in both
    /// of its forms, so the engine compares `{ return a }` with `= a`.
    fn body(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let of_function = node.kind() == "function_body";
        let braces = self.has_token(node, "{");
        if !braces && !of_function {
            return self.statements(node, depth, out);
        }
        let kind = if of_function {
            "function_body"
        } else {
            "block"
        };
        let mut body = leaf(kind, kind, node);
        if !braces {
            self.statements(node, depth + 1, &mut body.children);
        } else if let Some(statements) = self.child(node, "statements") {
            self.statements(statements, depth + 1, &mut body.children);
        }
        out.push(body);
    }

    /// Annotations, and one node for the words between two of them.
    fn modifiers(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let mut words: Option<(Node<'_>, Node<'_>, String)> = None;
        for child in self.children(node) {
            if child.child_count() > 0 && matches!(child.kind(), "annotation" | "context_receiver")
            {
                if let Some((from, to, text)) = words.take() {
                    out.push(over("modifiers", text, from, to));
                }
                self.node(child, depth, out);
            } else {
                let word = self.compact(child);
                words = Some(match words.take() {
                    None => (child, child, word),
                    Some((from, _, before)) => (from, child, format!("{before} {word}")),
                });
            }
        }
        if let Some((from, to, text)) = words {
            out.push(over("modifiers", text, from, to));
        }
    }

    /// `name`, `name: Type` or `(a, b)`, where a name is declared.
    fn binder(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        if node.kind() == "multi_variable_declaration" {
            let mut names = leaf("tuple_pattern", self.compact(node), node);
            for child in self.children(node).into_iter().filter(is_part) {
                self.binder(child, depth + 1, &mut names.children);
            }
            out.push(names);
            return;
        }
        for child in self.children(node).into_iter().filter(is_part) {
            if TYPE_KINDS.contains(&child.kind()) {
                self.annotated_type(child, depth, out);
            } else {
                self.node(child, depth, out);
            }
        }
    }

    /// The type of a variable or the return type of a function, in the node that the engine names
    /// it with.
    fn annotated_type(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let mut annotation = leaf("type_annotation", self.compact(node), node);
        self.node(node, depth + 1, &mut annotation.children);
        out.push(annotation);
    }

    /// The parameters of a function. The grammar puts the modifiers and the default value of a
    /// parameter beside it.
    fn parameters(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let mut list = leaf("formal_parameters", "formal_parameters", node);
        let mut modifiers: Option<Node<'_>> = None;
        for child in self.children(node).into_iter().filter(is_part) {
            match child.kind() {
                "parameter_modifiers" => modifiers = Some(child),
                "parameter" => {
                    let from = modifiers.unwrap_or(child);
                    let mut parameter = over("formal_parameter", self.name(child), from, child);
                    if let Some(modifiers) = modifiers.take() {
                        self.modifiers(modifiers, depth + 2, &mut parameter.children);
                    }
                    self.all(child, depth + 2, &mut parameter.children);
                    list.children.push(parameter);
                }
                _ => match list.children.last_mut() {
                    Some(parameter) => {
                        extend(parameter, child);
                        self.node(child, depth + 2, &mut parameter.children);
                    }
                    None => self.node(child, depth + 1, &mut list.children),
                },
            }
        }
        out.push(list);
    }

    fn property(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let local = node.parent().is_some_and(|parent| {
            parent.kind() == "control_structure_body" || parent.kind() == "statements"
        });
        let kind = if local {
            "local_variable_declaration"
        } else {
            "property_declaration"
        };
        let mut property = leaf(kind, kind, node);
        let mut declared = false;
        let mut after_equals = false;
        for child in self.children(node) {
            match child.kind() {
                "variable_declaration" | "multi_variable_declaration" => {
                    let label = match self.child(child, "simple_identifier") {
                        Some(name) => self.compact(name),
                        None => self.compact(child),
                    };
                    property.text = Some(label.clone());
                    let mut declarator = leaf("variable_declarator", label, child);
                    self.binder(child, depth + 2, &mut declarator.children);
                    property.children.push(declarator);
                    declared = true;
                }
                "=" => after_equals = true,
                "getter" | "setter" | "type_constraints" => {
                    self.node(child, depth + 1, &mut property.children)
                }
                _ if !child.is_named() => {}
                delegate if declared && (after_equals || delegate == "property_delegate") => {
                    // The value belongs to the name.
                    if let Some(declarator) = property
                        .children
                        .iter_mut()
                        .find(|c| c.node_type == "variable_declarator")
                    {
                        extend(declarator, child);
                        self.node(child, depth + 2, &mut declarator.children);
                    }
                    after_equals = false;
                }
                _ => self.node(child, depth + 1, &mut property.children),
            }
        }
        out.push(property);
    }

    /// `a.b`, `a?.b`, `a::b`: the parts of it, and the name after the dot. `parts` are the children
    /// of a node whose last child is the suffix.
    fn member(&self, parts: &[Node<'_>], depth: usize, out: &mut Vec<CstNode>) -> Option<String> {
        let (suffix, object) = parts.split_last()?;
        self.object(object, depth, out);
        let mut name = None;
        for part in self.children(*suffix) {
            match part.kind() {
                "." => {}
                "class" => {
                    name = Some("class".to_string());
                    out.push(leaf("identifier", "class", part));
                }
                "simple_identifier" => {
                    name = Some(self.compact(part));
                    self.node(part, depth, out);
                }
                _ if is_part(&part) => self.node(part, depth, out),
                _ => out.push(leaf("operator", self.syntax.text(part), part)),
            }
        }
        name
    }

    /// What stands before a suffix. An assignment writes `a!!.b = c` without a node for `a!!`.
    fn object(&self, parts: &[Node<'_>], depth: usize, out: &mut Vec<CstNode>) {
        match parts {
            [first, .., last] if !last.is_named() => {
                let mut checked = over("unary_expression", self.syntax.text(*last), *first, *last);
                self.each(parts, depth + 1, &mut checked.children);
                out.push(checked);
            }
            _ => self.each(parts, depth, out),
        }
    }

    fn call(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let mut call = leaf("method_invocation", "method_invocation", node);
        for child in self.children(node) {
            match child.kind() {
                "call_suffix" => self.all(child, depth + 1, &mut call.children),
                // `a.b(c)`: the parts of `a.b` belong to the call.
                "navigation_expression" => {
                    let name = self.member(&self.children(child), depth + 1, &mut call.children);
                    call.text = name.or(call.text);
                }
                "simple_identifier" => {
                    call.text = Some(self.compact(child));
                    self.node(child, depth + 1, &mut call.children);
                }
                _ => self.node(child, depth + 1, &mut call.children),
            }
        }
        out.push(call);
    }

    fn string(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let mut string = leaf("string_literal", "", node);
        let mut label = String::new();
        let mut at = node.start_byte();
        let mut opened: Option<Node<'_>> = None;
        for part in self.children(node) {
            match part.kind() {
                "interpolation_identifier_start" | "interpolation_expression_start" => {
                    opened = Some(part)
                }
                "interpolated_identifier" => {
                    let from = opened.take().unwrap_or(part);
                    let name = self.syntax.text(part);
                    let mut code = over("string_interpolation", format!("${name}"), from, part);
                    code.children.push(leaf("identifier", name, part));
                    string.children.push(code);
                }
                "interpolated_expression" => {
                    let from = opened.take().unwrap_or(part);
                    // The code in a string is written on one line, whatever its layout.
                    let inside = self.compact(part);
                    label.push_str(self.syntax.source.get(at..part.start_byte()).unwrap_or(""));
                    label.push_str(&inside);
                    at = part.end_byte();
                    let mut code =
                        over("string_interpolation", format!("${{{inside}}}"), from, part);
                    self.all(part, depth + 2, &mut code.children);
                    string.children.push(code);
                }
                _ => {}
            }
        }
        label.push_str(self.syntax.source.get(at..node.end_byte()).unwrap_or(""));
        string.text = Some(label);
        out.push(string);
    }

    /// The first name among the children of `node`.
    fn name(&self, node: Node<'_>) -> String {
        self.children(node)
            .into_iter()
            .find(|c| matches!(c.kind(), "simple_identifier" | "type_identifier"))
            .map_or_else(|| node.kind().to_string(), |name| self.compact(name))
    }

    fn path(&self, node: Node<'_>) -> String {
        let mut path = String::new();
        for part in self.children(node).into_iter().filter(is_part) {
            match part.kind() {
                // The grammar gives the dots of an import no node.
                "identifier" => path.push_str(&self.syntax.tokens(part).concat()),
                "wildcard_import" => path.push_str(".*"),
                "import_alias" => {
                    path.push_str(" as ");
                    path.push_str(&self.name(part));
                }
                _ => {}
            }
        }
        path
    }

    fn node(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let kind = node.kind();
        if TRIVIA.contains(&kind) {
            return;
        }
        if node.is_error() {
            // The engine keeps what was read whole in it, such as a function.
            let mut error = leaf("ERROR", "ERROR", node);
            if depth < MAX_NODE_DEPTH {
                self.statements(node, depth + 1, &mut error.children);
            }
            out.push(error);
            return;
        }
        if depth >= MAX_NODE_DEPTH && node.child_count() > 0 {
            out.push(leaf(kind, self.syntax.apart(node), node));
            return;
        }
        if TRANSPARENT.contains(&kind) {
            if kind == "import_list" || !self.children(node).iter().any(|c| c.kind() == "*") {
                return self.all(node, depth, out);
            }
        }
        if BINARY_KINDS.contains(&kind) {
            return self.binary(node, depth, out);
        }
        match kind {
            "package_header" | "import_header" => {
                let mut header = leaf(kind, self.path(node), node);
                if let Some(modifiers) = self.child(node, "modifiers") {
                    self.modifiers(modifiers, depth + 1, &mut header.children);
                }
                out.push(header);
            }
            "modifiers"
            | "parameter_modifiers"
            | "type_modifiers"
            | "type_parameter_modifiers"
            | "type_projection_modifiers" => self.modifiers(node, depth, out),
            "statements" => {
                let mut block = leaf("block", "block", node);
                self.statements(node, depth + 1, &mut block.children);
                out.push(block);
            }
            "function_body" | "control_structure_body" => self.body(node, depth, out),
            "function_value_parameters" => self.parameters(node, depth, out),
            "property_declaration" => self.property(node, depth, out),
            "call_expression" => self.call(node, depth, out),
            "function_declaration" | "anonymous_function" => {
                let (kind, label) = self.simple(node);
                let mut function = leaf(kind, label, node);
                let mut parameters = false;
                for child in self.children(node) {
                    parameters |= child.kind() == "function_value_parameters";
                    if parameters && TYPE_KINDS.contains(&child.kind()) {
                        self.annotated_type(child, depth + 1, &mut function.children);
                    } else {
                        self.each(&[child], depth + 1, &mut function.children);
                    }
                }
                out.push(function);
            }
            "string_literal" => self.string(node, depth, out),
            "variable_declaration" | "multi_variable_declaration" => self.binder(node, depth, out),
            "directly_assignable_expression" | "navigation_expression" | "indexing_expression" => {
                let parts = self.children(node);
                match parts.last().map(|last| last.kind()) {
                    Some("navigation_suffix") => {
                        let mut member = leaf("member_expression", "member_expression", node);
                        let name = self.member(&parts, depth + 1, &mut member.children);
                        member.text = name.or(member.text);
                        out.push(member);
                    }
                    Some("indexing_suffix") => {
                        let (suffix, object) = parts.split_at(parts.len() - 1);
                        let (object, suffix) = (suffix, object);
                        let mut item = leaf("subscript_expression", "subscript_expression", node);
                        self.object(object, depth + 1, &mut item.children);
                        self.all(suffix[0], depth + 1, &mut item.children);
                        out.push(item);
                    }
                    _ => self.each(&parts, depth, out),
                }
            }
            "class_body" | "enum_class_body" => {
                let kind = if kind == "class_body" {
                    kind
                } else {
                    "enum_body"
                };
                let mut body = leaf(kind, kind, node);
                self.members(node, depth + 1, &mut body.children);
                out.push(body);
            }
            "lambda_literal" => {
                let mut lambda = leaf(kind, kind, node);
                for child in self.children(node).into_iter().filter(is_part) {
                    if child.kind() == "statements" {
                        self.statements(child, depth + 1, &mut lambda.children);
                    } else {
                        self.node(child, depth + 1, &mut lambda.children);
                    }
                }
                out.push(lambda);
            }
            "value_argument" => self.argument(node, depth, out),
            "jump_expression" => self.jump(node, depth, out),
            _ if TYPE_KINDS.contains(&kind) => self.type_node(node, depth, out),
            _ => {
                let (kind, label) = self.simple(node);
                let mut plain = leaf(kind, label, node);
                self.all(node, depth + 1, &mut plain.children);
                // A leaf of the grammar is a leaf here, also when a keyword is its only child.
                if is_leaf(node.kind()) {
                    plain.children.clear();
                }
                if kind == "for_statement" {
                    // The engine looks for the name that a loop declares in the first place.
                    if let Some(at) = plain
                        .children
                        .iter()
                        .position(|c| c.node_type != "annotation")
                    {
                        plain.children.rotate_left(at);
                    }
                }
                out.push(plain);
            }
        }
    }

    /// The members of a class.
    fn members(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        for child in self.children(node).into_iter().filter(is_part) {
            let accessor = matches!(child.kind(), "getter" | "setter");
            match out
                .last_mut()
                .filter(|last| accessor && last.node_type == "property_declaration")
            {
                Some(property) => {
                    extend(property, child);
                    self.node(child, depth + 1, &mut property.children);
                }
                None => self.node(child, depth, out),
            }
        }
    }

    fn binary(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let mut binary = leaf("binary_expression", "", node);
        let parts = self.children(node);
        if let ("infix_expression", [left, operator, right]) = (node.kind(), parts.as_slice()) {
            // `a to b`: the operator is a function, and its name is a named node.
            self.node(*left, depth + 1, &mut binary.children);
            let name = self.compact(*operator);
            binary.children.push(leaf("operator", name, *operator));
            self.node(*right, depth + 1, &mut binary.children);
        } else {
            self.each(&parts, depth + 1, &mut binary.children);
        }
        let operator = binary.children.iter().find(|c| c.node_type == "operator");
        // The grammar's `<` is punctuation elsewhere.
        binary.text = Some(match operator {
            Some(operator) => operator.text_or_empty().to_string(),
            None => {
                let token = parts.iter().find(|c| !c.is_named()).copied();
                let text = token.map_or("", |t| self.syntax.text(t)).to_string();
                if let Some(token) = token {
                    let at = binary.children.len().min(1);
                    binary
                        .children
                        .insert(at, leaf("operator", text.clone(), token));
                }
                text
            }
        });
        out.push(binary);
    }

    fn argument(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let parts = self.children(node);
        if let Some(at) = parts.iter().position(|c| c.kind() == "=" && !c.is_named()) {
            let mut named = leaf("named_argument", self.name(node), node);
            self.each(&parts[..at], depth + 1, &mut named.children);
            self.each(&parts[at + 1..], depth + 1, &mut named.children);
            out.push(named);
        } else {
            self.each(&parts, depth, out);
        }
    }

    fn jump(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let parts = self.children(node);
        let word = parts.first().map_or("", |first| self.syntax.text(*first));
        let kind = match word.trim_end_matches('@') {
            "throw" => "throw_statement",
            "break" => "break_statement",
            "continue" => "continue_statement",
            _ => "return_statement",
        };
        let mut jump = leaf(kind, kind, node);
        self.each(parts.get(1..).unwrap_or(&[]), depth + 1, &mut jump.children);
        out.push(jump);
    }

    fn type_node(&self, node: Node<'_>, depth: usize, out: &mut Vec<CstNode>) {
        let label = self.compact(node);
        let arguments = self.child(node, "type_arguments");
        if matches!(node.kind(), "user_type" | "dynamic") && arguments.is_none() {
            out.push(leaf("type_identifier", label, node));
            return;
        }
        let kind = match node.kind() {
            "user_type" => "generic_type",
            kind => kind,
        };
        let mut typed = leaf(kind, label, node);
        for child in self.children(node) {
            match child.kind() {
                "quest" => {}
                _ if is_part(&child) => self.node(child, depth + 1, &mut typed.children),
                _ => {}
            }
        }
        out.push(typed);
    }

    /// The kind and label of a node that keeps its own children.
    fn simple(&self, node: Node<'_>) -> (&'static str, String) {
        let kind = node.kind();
        let text = || self.compact(node);
        let literal = || self.syntax.text(node).to_string();
        match kind {
            "simple_identifier" => ("identifier", text()),
            "type_identifier" => match node.parent().map(|p| p.kind()) {
                Some(
                    "class_declaration" | "object_declaration" | "companion_object" | "type_alias",
                ) => ("identifier", text()),
                _ => ("type_identifier", text()),
            },
            "integer_literal" => ("integer_literal", literal()),
            "long_literal" | "unsigned_literal" => {
                match self.children(node).first().map(|c| c.kind()) {
                    Some("hex_literal") => ("hex_integer_literal", literal()),
                    Some("bin_literal") => ("binary_integer_literal", literal()),
                    _ => ("integer_literal", literal()),
                }
            }
            "hex_literal" => ("hex_integer_literal", literal()),
            "bin_literal" => ("binary_integer_literal", literal()),
            "real_literal" => ("float_literal", literal()),
            "class_declaration" => {
                let kind = if self.has_token(node, "interface") {
                    "interface_declaration"
                } else if self.has_token(node, "enum") {
                    "enum_declaration"
                } else {
                    "class_declaration"
                };
                (kind, self.name(node))
            }
            "companion_object" => match self.child(node, "type_identifier") {
                Some(name) => (kind, self.compact(name)),
                None => (kind, "companion".to_string()),
            },
            "function_declaration" => (
                kind,
                self.child(node, "simple_identifier")
                    .map_or_else(|| kind.to_string(), |name| self.compact(name)),
            ),
            "object_declaration" | "parameter" | "type_alias" | "type_parameter" => {
                (kind, self.name(node))
            }
            "class_parameter" | "parameter_with_optional_type" => {
                ("formal_parameter", self.name(node))
            }
            "enum_entry" => ("enum_constant", self.name(node)),
            "secondary_constructor" => ("constructor_declaration", "constructor".to_string()),
            "getter" => (kind, "get".to_string()),
            "setter" => (kind, "set".to_string()),
            "annotation" | "file_annotation" => (kind, self.head(node)),
            "constructor_invocation" => (kind, self.head(node)),
            "constructor_delegation_call" => (kind, self.head(node)),
            "delegation_specifier" => (kind, self.head(node)),
            "value_arguments" => ("argument_list", "argument_list".to_string()),
            "as_expression" => {
                let to = self.children(node).last().map(|to| self.compact(*to));
                ("cast_expression", to.unwrap_or_default())
            }
            "spread_expression" => ("spread_element", "spread_element".to_string()),
            "catch_block" => ("catch_clause", "catch_clause".to_string()),
            "finally_block" => ("finally_clause", "finally_clause".to_string()),
            "do_while_statement" => ("do_statement", "do_statement".to_string()),
            "prefix_expression" | "postfix_expression" => {
                let operator = self
                    .children(node)
                    .into_iter()
                    .find(|c| !c.is_named())
                    .map_or("", |c| self.syntax.text(c));
                match operator {
                    "++" | "--" => ("update_expression", operator.to_string()),
                    _ => ("unary_expression", operator.to_string()),
                }
            }
            "assignment" => {
                let left = self.children(node).first().map(|left| self.compact(*left));
                ("assignment_expression", left.unwrap_or_default())
            }
            "label" => (kind, text().trim_matches('@').to_string()),
            "callable_reference" | "type_test" | "range_test" => (kind, text()),
            _ if is_leaf(kind) => (kind, text()),
            _ => (kind, kind.to_string()),
        }
    }

    /// The text of `node` up to its arguments.
    fn head(&self, node: Node<'_>) -> String {
        let mut head = String::new();
        for child in self.children(node) {
            match child.kind() {
                "value_arguments" => break,
                "@" => {}
                "constructor_invocation" | "explicit_delegation" => {
                    append(&mut head, &self.head(child))
                }
                "by" => break,
                _ => append(&mut head, &self.compact(child)),
            }
        }
        head
    }
}

fn is_leaf(kind: &str) -> bool {
    matches!(
        kind,
        "binding_pattern_kind"
            | "boolean_literal"
            | "character_literal"
            | "label"
            | "long_literal"
            | "null_literal"
            | "reification_modifier"
            | "shebang_line"
            | "simple_identifier"
            | "super_expression"
            | "this_expression"
            | "type_identifier"
            | "unsigned_literal"
            | "use_site_target"
            | "variance_modifier"
            | "visibility_modifier"
            | "wildcard_import"
    )
}
