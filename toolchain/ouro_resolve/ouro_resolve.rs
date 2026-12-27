use ouro_index_vec::{Delta, IndexVec, MaxOr};
use ouro_parse_types::{Node, NodeId, NodeSource, Nodes};
use ouro_tokenize_types::ByteSpans;
use std::collections::HashMap;
use std::range::Range;

ouro_index_vec::define_index_type! {
    pub struct RefId = u32;
}

ouro_index_vec::define_index_type! {
    pub struct ItemId = u32;
}

#[derive(Copy, Clone, Debug)]
pub enum RefTarget {
    Unresolved { scope_start: NodeId, depth: u32 },
    Item { def_node: NodeId, item: ItemId },
    Local { def_node: NodeId, de_bruijn: u32 },
}

impl RefTarget {
    pub fn def_node(self) -> Option<NodeId> {
        match self {
            RefTarget::Item { def_node, .. } | RefTarget::Local { def_node, .. } => Some(def_node),
            RefTarget::Unresolved { .. } => None,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub nodes: Range<NodeId>,
    pub refs: Range<RefId>,
}

#[derive(Debug)]
pub struct Ref {
    pub target: RefTarget,
    pub next: MaxOr<RefId>,
}

enum StackEntry {
    Open { prev_scope_start: NodeId },
    Def { def_node: NodeId, kind: DefKind },
}

enum DefKind {
    Item(ItemId),
    Local { prev_scope_start: NodeId },
}

#[derive(Default)]
struct DedupEntry {
    head: MaxOr<RefId>,
    last_scope: MaxOr<NodeId>,
}

#[derive(Default)]
struct Resolver<'a> {
    scope_start: NodeId,
    local_depth: u32,
    stack: Vec<StackEntry>,
    dedup: HashMap<&'a str, DedupEntry>,
    out: Resolve,
}

impl<'a> Resolver<'a> {
    fn open_item(&mut self, node: NodeId) {
        let ref_start = self.out.refs.next_idx();
        let item = self.out.items.push(Item {
            nodes: (node..node).into(),
            refs: (ref_start..ref_start).into(),
        });
        self.stack.push(StackEntry::Def {
            def_node: node,
            kind: DefKind::Item(item),
        });
    }

    fn close_item(&mut self, node: NodeId) {
        let Some(&StackEntry::Def {
            kind: DefKind::Item(item),
            ..
        }) = self.stack.last()
        else {
            unreachable!("item end without matching item on stack");
        };
        self.out.items[item].nodes.end = node + Delta::ONE;
        self.out.items[item].refs.end = self.out.refs.next_idx();
    }

    fn push_local(&mut self, node: NodeId) {
        self.stack.push(StackEntry::Def {
            def_node: node,
            kind: DefKind::Local {
                prev_scope_start: self.scope_start,
            },
        });
        self.scope_start = node;
        self.local_depth += 1;
    }

    fn push_ref(&mut self, node: NodeId, source: NodeSource<'a>) {
        let entry = self.dedup.entry(source.text(node)).or_default();
        entry.head = MaxOr::new(self.out.refs.push(Ref {
            target: RefTarget::Unresolved {
                scope_start: self.scope_start,
                depth: self.local_depth,
            },
            next: entry.head,
        }));
    }

    fn open_scope(&mut self, node: NodeId) {
        self.stack.push(StackEntry::Open {
            prev_scope_start: self.scope_start,
        });
        self.scope_start = node;
    }

    fn close_scope(&mut self, source: NodeSource<'a>) {
        loop {
            let (def_node, def_kind) = match self.stack.pop().expect(
                "shouldn't run out of elements because we stop as soon as we hit matching open",
            ) {
                StackEntry::Open { prev_scope_start } => {
                    self.scope_start = prev_scope_start;
                    break;
                }
                StackEntry::Def { def_node, kind } => (def_node, kind),
            };

            let entry = self.dedup.entry(source.text(def_node)).or_default();

            if let DefKind::Item(item) = def_kind {
                if entry.last_scope.into_non_max() == Some(self.scope_start) {
                    self.out.duplicates.push(item);
                    continue;
                }
                entry.last_scope = MaxOr::new(self.scope_start);
            }

            let first_ref = entry.head;
            let mut last_ref = MaxOr::max();
            while let Some(head_ref) = entry.head.into_non_max() {
                let RefTarget::Unresolved {
                    scope_start: ref_scope_start,
                    depth: ref_depth,
                } = self.out.refs[head_ref].target
                else {
                    unreachable!("pending list only contains unresolved refs");
                };
                if ref_scope_start < self.scope_start {
                    break;
                }
                self.out.refs[head_ref].target = match def_kind {
                    DefKind::Item(item) => RefTarget::Item { def_node, item },
                    DefKind::Local { .. } => RefTarget::Local {
                        def_node,
                        de_bruijn: ref_depth - self.local_depth,
                    },
                };
                entry.head = self.out.refs[head_ref].next;
                last_ref = MaxOr::new(head_ref);
            }
            if let Some(last_ref) = last_ref.into_non_max() {
                self.out.refs[last_ref].next = first_ref;
            }
            if let DefKind::Local { prev_scope_start } = def_kind {
                self.scope_start = prev_scope_start;
                self.local_depth -= 1;
            }
        }
    }

    fn step(&mut self, node: NodeId, node_kind: Node, source: NodeSource<'a>) {
        match node_kind {
            Node::StructIdent | Node::FnIdent | Node::ConstIdent => {
                self.open_item(node);
            }
            Node::FnParamIdent | Node::LetIdent | Node::StructFieldIdent => {
                self.push_local(node);
            }
            Node::Ident => self.push_ref(node, source),
            Node::FileBegin
            | Node::StructBodyBegin
            | Node::FnParams
            | Node::Block
            | Node::IfThen => self.open_scope(node),
            Node::FileEnd | Node::BlockEnd => self.close_scope(source),
            Node::StructBodyEnd | Node::FnBodyEnd => {
                self.close_scope(source);
                self.close_item(node);
            }
            Node::ConstEnd => self.close_item(node),
            _ => {}
        }
    }
}

pub fn resolve(nodes: &Nodes, spans: &ByteSpans, source: &str) -> Resolve {
    let mut resolver = Resolver::default();
    let node_source = nodes.source(spans, source);
    for (node, &node_kind) in nodes.nodes.iter_enumerated() {
        resolver.step(node, node_kind, node_source);
    }
    resolver.out
}

#[derive(Debug, Default)]
pub struct Resolve {
    pub refs: IndexVec<RefId, Ref>,
    pub items: IndexVec<ItemId, Item>,
    pub duplicates: Vec<ItemId>,
}
