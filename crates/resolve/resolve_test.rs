use parse::parse;
use parse_types::Node;
use resolve::*;
use tokenize::tokenize;
use tokenize_types::Token;

fn pprint_name_resolve(input: &str) -> String {
    use std::fmt::Write as _;

    let tokenize = tokenize(input);
    let parse = parse(&tokenize.tokens);
    parse.ok.as_ref().unwrap();
    let resolve = resolve(&parse.nodes, &tokenize.spans, input);
    let mut iter = resolve.refs.iter();

    let mut out = String::new();
    let node_source = parse.nodes.source(&tokenize.spans, input);
    for (node_id, &node) in parse.nodes.nodes.iter_enumerated() {
        write!(out, "{} {node:?}", node_id.raw()).unwrap();
        if node.has_token() {
            let string = node_source.text(node_id);
            write!(out, " {string:?}").unwrap();
        }

        if let Node::Ident = node {
            let opt_def = iter.next().expect("should align");
            write!(out, " -> {:?}", opt_def.target).unwrap();
        }
        writeln!(out).unwrap();
    }
    assert!(iter.next().is_none(), "didn't consume all refs?");
    out
}

macro_rules! case {
    ($($tt:tt)*) => {
        pprint_name_resolve(stringify!($($tt)*))
    };
}

#[test]
fn test_resolve() {
    insta::assert_snapshot!(case! {
        fn foo(a: i32, b: i32) {
            let c = add(a * a, b);
            c
        }

        fn add(a: i32, b: i32) {
            a + b + c
        }
    });
}

#[test]
fn test_struct_visible_in_its_body() {
    insta::assert_snapshot!(case! {
        struct Thing {
            fn new(a: 1) {
                Thing
            }
        }
    });
}

#[test]
fn test_params_can_refer_to_prior_params() {
    insta::assert_snapshot!(case! {
        fn foo(T: type, n: T) {}
    });
}

#[test]
fn test_duplicate_definitions() {
    let resolve_src = |input: &str| {
        let tokenize = tokenize(input);
        let parse = parse(&tokenize.tokens);
        parse.ok.as_ref().unwrap();
        resolve(&parse.nodes, &tokenize.spans, input)
    };

    assert_eq!(resolve_src("fn foo() {} fn foo() {}").duplicates.len(), 1);
    assert_eq!(
        resolve_src("fn foo() {} fn foo() {} fn bar() { foo() }")
            .duplicates
            .len(),
        1
    );
    assert!(
        resolve_src("struct A { fn foo() {} } fn foo() {}")
            .duplicates
            .is_empty()
    );
    assert!(
        resolve_src("struct A { fn foo() {} } struct B { fn foo() {} }")
            .duplicates
            .is_empty()
    );
    assert_eq!(
        resolve_src("fn foo() {} struct A { fn foo() {} } fn foo() {}")
            .duplicates
            .len(),
        1
    );
}

#[test]
fn test_let_shadowing() {
    insta::assert_snapshot!(case! {
        fn f(x: i32) {
            let x = x + 1;
            let x = { let a = 1; x };
            x
        }
    });
}

#[test]
fn test_ref_rings() {
    let input = "fn f(x: i32) { let y = x + x; let x = x; x + y }";
    let tokenize = tokenize(input);
    let parse = parse(&tokenize.tokens);
    parse.ok.as_ref().unwrap();
    let res = resolve(&parse.nodes, &tokenize.spans, input);

    let ring = |start: RefId| {
        let mut out = vec![start.raw()];
        let mut cur = res.refs[start].next.into_non_max().unwrap();
        while cur != start {
            out.push(cur.raw());
            cur = res.refs[cur].next.into_non_max().unwrap();
        }
        out
    };

    // Refs in order: 0=i32, 1=x, 2=x, 3=x (all param x), 4=x (let x), 5=y (let y)
    assert_eq!(ring(RefId::from_raw(1)), vec![1, 3, 2]);
    assert_eq!(ring(RefId::from_raw(4)), vec![4]);
    assert_eq!(ring(RefId::from_raw(5)), vec![5]);
}

#[test]
fn test_local_slots_across_params_blocks_and_shadowing() {
    insta::assert_snapshot!(case! {
        fn id(T: type, x: T) T {
            { let a = 1; x } + { let x = x + 1; x }
        }
    });
}

#[test]
fn test_struct_fields_are_not_locals() {
    let src = "\
        fn payload() type { i32 } \
        struct Outer { \
            kind: bool, \
            payload: payload(self.kind), \
            extra: payload(self.kind), \
            fn make(v: i32) Outer { Outer(v, kind) } \
        }";
    let tok = tokenize(src);
    let parsed = parse(&tok.tokens);
    parsed.ok.as_ref().unwrap();
    let res = resolve(&parsed.nodes, &tok.spans, src);

    let payload_fn = ItemId::from_raw(0);
    let outer = ItemId::from_raw(1);
    let make = ItemId::from_raw(2);

    let outer_refs: Vec<_> = res.item_refs(outer).map(|r| res.refs[r].target).collect();
    assert_eq!(outer_refs.len(), 5);
    assert!(matches!(outer_refs[1], RefTarget::Item { item, .. } if item == payload_fn));
    assert!(matches!(outer_refs[2], RefTarget::Unresolved { .. }));
    assert!(matches!(outer_refs[3], RefTarget::Item { item, .. } if item == payload_fn));
    assert!(matches!(outer_refs[4], RefTarget::Unresolved { .. }));

    let make_refs: Vec<_> = res.item_refs(make).map(|r| res.refs[r].target).collect();
    assert_eq!(make_refs.len(), 5);
    assert!(matches!(make_refs[1], RefTarget::Item { item, .. } if item == outer));
    assert!(matches!(make_refs[2], RefTarget::Item { item, .. } if item == outer));
    assert!(matches!(make_refs[3], RefTarget::Local { slot: 0, .. }));
    assert!(matches!(make_refs[4], RefTarget::Unresolved { .. }));
}

#[test]
fn test_item_node_and_ref_ranges() {
    let input = "const A = id(T, 42);
                 const T = id(type, i32);
                 fn id(T: type, x: T) T { x }";
    let tokenized = tokenize(input);
    let parsed = parse(&tokenized.tokens);
    parsed.ok.as_ref().unwrap();
    let res = resolve(&parsed.nodes, &tokenized.spans, input);

    assert_eq!(res.item_node_ranges.len(), 3);
    for item in res.item_node_ranges.indices() {
        let ident_count = res
            .item_nodes(item)
            .filter(|&n| parsed.nodes.nodes[n] == Node::Ident)
            .count();
        assert_eq!(res.item_refs(item).count(), ident_count);
    }

    assert_eq!(
        parsed.nodes.nodes[res.item_node_ranges[ItemId::from_raw(0)].start],
        Node::ConstIdent
    );
    assert_eq!(
        parsed.nodes.nodes[res.item_node_ranges[ItemId::from_raw(1)].start],
        Node::ConstIdent
    );
    assert_eq!(
        parsed.nodes.nodes[res.item_node_ranges[ItemId::from_raw(2)].start],
        Node::FnIdent
    );
    assert_eq!(
        res.item_ref_ranges[ItemId::from_raw(0)],
        (RefId::from_raw(0)..RefId::from_raw(2)).into()
    );
    assert_eq!(
        res.item_ref_ranges[ItemId::from_raw(1)],
        (RefId::from_raw(2)..RefId::from_raw(5)).into()
    );
    assert_eq!(
        res.item_ref_ranges[ItemId::from_raw(2)],
        (RefId::from_raw(5)..RefId::from_raw(9)).into()
    );

    let nested_src = "\
        struct Outer { \
            a: i32, \
            struct Empty {} \
            struct A { \
                struct A1 { x: i32 } \
                const K = 1; \
            } \
            b: A, \
            struct B { y: i32 } \
            fn helper() Outer { Outer(1) } \
        } \
        struct OnlyChildren { \
            fn f() i32 { 1 } \
        }";
    let nested_tok = tokenize(nested_src);
    let nested_parsed = parse(&nested_tok.tokens);
    nested_parsed.ok.as_ref().unwrap();
    let nested_res = resolve(&nested_parsed.nodes, &nested_tok.spans, nested_src);
    assert_eq!(nested_res.item_node_ranges.len(), 9);

    for item in nested_res.item_node_ranges.indices() {
        let ident_count = nested_res
            .item_nodes(item)
            .filter(|&n| nested_parsed.nodes.nodes[n] == Node::Ident)
            .count();
        assert_eq!(nested_res.item_refs(item).count(), ident_count);
    }

    let outer = ItemId::from_raw(0);
    let empty = ItemId::from_raw(1);
    let a = ItemId::from_raw(2);
    let a1 = ItemId::from_raw(3);
    let k = ItemId::from_raw(4);
    let b = ItemId::from_raw(5);
    let helper = ItemId::from_raw(6);
    let only_children = ItemId::from_raw(7);

    assert_eq!(
        nested_res.item_links[outer].first_child.into_non_max(),
        Some(empty)
    );
    assert_eq!(
        nested_res.item_links[empty].next_sibling.into_non_max(),
        Some(a)
    );
    assert_eq!(
        nested_res.item_links[a].first_child.into_non_max(),
        Some(a1)
    );
    assert_eq!(
        nested_res.item_links[a1].next_sibling.into_non_max(),
        Some(k)
    );
    assert_eq!(nested_res.item_links[k].next_sibling.into_non_max(), None);
    assert_eq!(
        nested_res.item_links[a].next_sibling.into_non_max(),
        Some(b)
    );
    assert_eq!(
        nested_res.item_links[b].next_sibling.into_non_max(),
        Some(helper)
    );
    assert_eq!(
        nested_res.item_links[helper].next_sibling.into_non_max(),
        None
    );

    let outer_nodes: Vec<Node> = nested_res
        .item_nodes(outer)
        .map(|n| nested_parsed.nodes.nodes[n])
        .collect();
    assert!(!outer_nodes.contains(&Node::FnIdent));
    assert!(!outer_nodes.contains(&Node::ConstIdent));
    assert_eq!(
        outer_nodes
            .iter()
            .filter(|&&n| n == Node::StructIdent)
            .count(),
        1
    );
    assert_eq!(nested_res.item_refs(outer).count(), 2);
    assert_eq!(nested_res.item_refs(empty).count(), 0);
    assert_eq!(nested_res.item_refs(only_children).count(), 0);
}

#[test]
fn test_idents_intern_and_find() {
    let empty_tok = tokenize("");
    let empty = Idents::default();
    assert!(empty.is_empty());
    assert_eq!(empty.find("", &empty_tok.spans, ""), None);
    assert_eq!(empty.find("foo", &empty_tok.spans, ""), None);

    let src = "a b c d e f g h i j k l m n o p q r s t a j t";
    let tok = tokenize(src);
    let mut idents = Idents::default();

    let mut seen = Vec::new();
    for (token_id, &token) in tok.tokens.iter_enumerated() {
        if token == Token::Ident {
            let id = idents.intern(token_id, &tok.spans, src);
            seen.push((id, tok.spans.to_span(token_id).lookup(src)));
        }
    }

    assert_eq!(idents.len(), 20);
    assert_eq!(seen[0].0, seen[20].0);
    assert_eq!(seen[9].0, seen[21].0);
    assert_eq!(seen[19].0, seen[22].0);
    for &(id, name) in &seen {
        assert_eq!(idents.text(id, &tok.spans, src), name);
        assert_eq!(idents.find(name, &tok.spans, src), Some(id));
    }
    assert_eq!(idents.find("", &tok.spans, src), None);
    assert_eq!(idents.find("nope", &tok.spans, src), None);
}
