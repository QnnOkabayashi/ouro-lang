use hashbrown::{DefaultHashBuilder, HashTable};
use index_vec::{Delta, Idx, IndexSlice, IndexVec, MaxOr};
use parse_types::{Node, NodeId, Nodes};
use std::hash::{BuildHasher, Hasher};
use std::range::Range;
use tokenize_types::{ByteSpans, TokenId};

index_vec::define_index_type! {
    pub struct IdentId = u32;
}

fn hash_str(hasher: &DefaultHashBuilder, s: &str) -> u64 {
    let mut h = hasher.build_hasher();
    h.write(s.as_bytes());
    h.finish()
}

#[derive(Debug, Default)]
pub struct Idents {
    tokens: IndexVec<IdentId, TokenId>,
    table: HashTable<IdentId>,
    hasher: DefaultHashBuilder,
}

impl Idents {
    pub fn len(&self) -> usize {
        self.tokens.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    pub fn text<'a>(&self, id: IdentId, spans: &ByteSpans, source: &'a str) -> &'a str {
        spans.to_span(self.tokens[id]).lookup(source)
    }

    pub fn find(&self, name: &str, spans: &ByteSpans, source: &str) -> Option<IdentId> {
        let hash = hash_str(&self.hasher, name);
        self.table
            .find(hash, |&id| self.text(id, spans, source) == name)
            .copied()
    }

    pub fn intern(&mut self, token: TokenId, spans: &ByteSpans, source: &str) -> IdentId {
        let name = spans.to_span(token).lookup(source);
        let hash = hash_str(&self.hasher, name);
        if let Some(&id) = self
            .table
            .find(hash, |&id| self.text(id, spans, source) == name)
        {
            return id;
        }
        let id = self.tokens.push(token);
        let tokens = &self.tokens;
        let hasher = &self.hasher;
        self.table.insert_unique(hash, id, |&id| {
            hash_str(hasher, spans.to_span(tokens[id]).lookup(source))
        });
        id
    }
}

index_vec::define_index_type! {
    pub struct RefId = u32;
}

index_vec::define_index_type! {
    pub struct ItemId = u32;
}

#[derive(Copy, Clone, Debug)]
pub enum RefTarget {
    Unresolved { scope_start: NodeId, ident: IdentId },
    Item { def_node: NodeId, item: ItemId },
    Local { def_node: NodeId, slot: u32 },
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
pub struct ItemLinks {
    pub first_child: MaxOr<ItemId>,
    pub next_sibling: MaxOr<ItemId>,
}

#[derive(Debug)]
pub struct Ref {
    pub target: RefTarget,
    pub next: MaxOr<RefId>,
}

#[derive(Copy, Clone)]
enum StackEntry {
    Open {
        prev_scope_start: NodeId,
    },
    Item {
        item: ItemId,
        ident: IdentId,
        prev_item: MaxOr<ItemId>,
    },
    Local {
        def_node: NodeId,
        ident: IdentId,
        prev_scope_start: NodeId,
    },
}

#[derive(Default)]
struct IdentState {
    head: MaxOr<RefId>,
    last_scope: MaxOr<NodeId>,
}

struct Resolver<'a> {
    nodes: &'a Nodes,
    spans: &'a ByteSpans,
    source: &'a str,
    scope_start: NodeId,
    local_depth: u32,
    cur_item: MaxOr<ItemId>,
    last_child: MaxOr<ItemId>,
    stack: Vec<StackEntry>,
    ident_state: IndexVec<IdentId, IdentState>,
    out: Resolve,
}

impl<'a> Resolver<'a> {
    fn intern(&mut self, node: NodeId) -> IdentId {
        let token = self.nodes.tokens[node];
        let id = self.out.idents.intern(token, self.spans, self.source);
        if id == self.ident_state.next_idx() {
            self.ident_state.push(IdentState::default());
        }
        id
    }

    fn open_item(&mut self, node: NodeId, ident: IdentId) {
        assert_eq!(
            self.local_depth, 0,
            "nested items cannot open inside local scopes",
        );
        let ref_start = self.out.refs.next_idx();
        let item = self.out.item_node_ranges.push((node..node).into());
        self.out.item_ref_ranges.push((ref_start..ref_start).into());
        self.out.item_links.push(ItemLinks {
            first_child: MaxOr::max(),
            next_sibling: MaxOr::max(),
        });
        if let Some(parent) = self.cur_item.into_non_max() {
            match self.last_child.into_non_max() {
                Some(prev) => self.out.item_links[prev].next_sibling = MaxOr::new(item),
                None => self.out.item_links[parent].first_child = MaxOr::new(item),
            }
        }
        self.stack.push(StackEntry::Item {
            item,
            ident,
            prev_item: self.cur_item,
        });
        self.cur_item = MaxOr::new(item);
        self.last_child = MaxOr::max();
    }

    fn close_item(&mut self, node: NodeId) {
        let Some(&StackEntry::Item {
            item, prev_item, ..
        }) = self.stack.last()
        else {
            unreachable!("item end without matching open item");
        };
        assert_eq!(
            self.cur_item.into_non_max(),
            Some(item),
            "stack top must match currently open item",
        );
        self.out.item_node_ranges[item].end = node + Delta::ONE;
        self.out.item_ref_ranges[item].end = self.out.refs.next_idx();
        self.cur_item = prev_item;
        self.last_child = MaxOr::new(item);
    }

    fn push_local(&mut self, node: NodeId, ident: IdentId) {
        self.stack.push(StackEntry::Local {
            def_node: node,
            ident,
            prev_scope_start: self.scope_start,
        });
        self.scope_start = node;
        self.local_depth += 1;
    }

    fn push_ref(&mut self, ident: IdentId) {
        let state = &mut self.ident_state[ident];
        state.head = MaxOr::new(self.out.refs.push(Ref {
            target: RefTarget::Unresolved {
                scope_start: self.scope_start,
                ident,
            },
            next: state.head,
        }));
    }

    fn open_scope(&mut self, node: NodeId) {
        self.stack.push(StackEntry::Open {
            prev_scope_start: self.scope_start,
        });
        self.scope_start = node;
    }

    fn close_scope(&mut self) {
        loop {
            let entry = self.stack.pop().expect(
                "shouldn't run out of elements because we stop as soon as we hit matching open",
            );
            let (ident, target) = match entry {
                StackEntry::Open { prev_scope_start } => {
                    self.scope_start = prev_scope_start;
                    break;
                }
                StackEntry::Item { item, ident, .. } => {
                    let def_node = self.out.item_node_ranges[item].start;
                    (ident, RefTarget::Item { def_node, item })
                }
                StackEntry::Local {
                    def_node, ident, ..
                } => (
                    ident,
                    RefTarget::Local {
                        def_node,
                        slot: self.local_depth - 1,
                    },
                ),
            };

            let state = &mut self.ident_state[ident];

            if let StackEntry::Item { item, .. } = entry {
                if state.last_scope.into_non_max() == Some(self.scope_start) {
                    self.out.duplicates.push(item);
                    continue;
                }
                state.last_scope = MaxOr::new(self.scope_start);
            }

            let first_ref = state.head;
            let mut last_ref = MaxOr::max();
            while let Some(head_ref) = state.head.into_non_max() {
                let RefTarget::Unresolved {
                    scope_start: ref_scope_start,
                    ..
                } = self.out.refs[head_ref].target
                else {
                    unreachable!("pending list only contains unresolved refs");
                };
                if ref_scope_start < self.scope_start {
                    break;
                }
                self.out.refs[head_ref].target = target;
                state.head = self.out.refs[head_ref].next;
                last_ref = MaxOr::new(head_ref);
            }
            if let Some(last_ref) = last_ref.into_non_max() {
                self.out.refs[last_ref].next = first_ref;
            }
            if let StackEntry::Local {
                prev_scope_start, ..
            } = entry
            {
                self.scope_start = prev_scope_start;
                self.local_depth -= 1;
            }
        }
    }

    fn step(&mut self, node_id: NodeId, node: Node) {
        match node {
            Node::StructIdent | Node::FnIdent | Node::ConstIdent => {
                let ident = self.intern(node_id);
                self.open_item(node_id, ident);
            }
            Node::FnParamIdent | Node::LetIdent => {
                let ident = self.intern(node_id);
                self.push_local(node_id, ident);
            }
            Node::Ident => {
                let ident = self.intern(node_id);
                self.push_ref(ident);
            }
            Node::FileBegin
            | Node::StructBodyBegin
            | Node::FnParams
            | Node::Block
            | Node::IfThen => self.open_scope(node_id),
            Node::FileEnd | Node::BlockEnd => self.close_scope(),
            Node::StructBodyEnd | Node::FnBodyEnd => {
                self.close_scope();
                self.close_item(node_id);
            }
            Node::ConstEnd => self.close_item(node_id),
            _ => {}
        }
    }
}

pub fn resolve(nodes: &Nodes, spans: &ByteSpans, source: &str) -> Resolve {
    let mut resolver = Resolver {
        nodes,
        spans,
        source,
        scope_start: NodeId::default(),
        local_depth: 0,
        cur_item: MaxOr::max(),
        last_child: MaxOr::max(),
        stack: Vec::new(),
        ident_state: IndexVec::new(),
        out: Resolve::default(),
    };
    for (node_id, &node) in nodes.nodes.iter_enumerated() {
        resolver.step(node_id, node);
    }
    resolver.out
}

#[derive(Debug, Default)]
pub struct Resolve {
    pub idents: Idents,
    pub refs: IndexVec<RefId, Ref>,
    pub item_node_ranges: IndexVec<ItemId, Range<NodeId>>,
    pub item_ref_ranges: IndexVec<ItemId, Range<RefId>>,
    pub item_links: IndexVec<ItemId, ItemLinks>,
    pub duplicates: Vec<ItemId>,
}

impl Resolve {
    pub fn item_nodes(&self, item: ItemId) -> ItemIter<'_, NodeId> {
        ItemIter::new(&self.item_node_ranges[..], &self.item_links[..], item)
    }

    pub fn item_refs(&self, item: ItemId) -> ItemIter<'_, RefId> {
        ItemIter::new(&self.item_ref_ranges[..], &self.item_links[..], item)
    }
}

pub struct ItemIter<'a, I> {
    ranges: &'a IndexSlice<ItemId, Range<I>>,
    links: &'a IndexSlice<ItemId, ItemLinks>,
    range: Range<I>,
    next_child: MaxOr<ItemId>,
}

impl<'a, I: Copy> ItemIter<'a, I> {
    fn new(
        ranges: &'a IndexSlice<ItemId, Range<I>>,
        links: &'a IndexSlice<ItemId, ItemLinks>,
        item: ItemId,
    ) -> Self {
        Self {
            ranges,
            links,
            range: ranges[item],
            next_child: links[item].first_child,
        }
    }
}

impl<I: Idx> Iterator for ItemIter<'_, I> {
    type Item = I;

    fn next(&mut self) -> Option<I> {
        while let Some(child) = self.next_child.into_non_max() {
            let child_range = self.ranges[child];
            if self.range.start.index() < child_range.start.index() {
                break;
            }
            self.range.start = child_range.end;
            self.next_child = self.links[child].next_sibling;
        }
        let start = self.range.start.index();
        if start < self.range.end.index() {
            let id = self.range.start;
            self.range.start = I::from_usize(start + 1);
            Some(id)
        } else {
            None
        }
    }
}
