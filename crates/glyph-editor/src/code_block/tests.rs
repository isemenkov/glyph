use super::*;

fn scan(source: &str, tab_width: usize) -> Vec<(usize, usize)> {
    let text = Rope::from_str(source);
    indent_blocks(
        &mut Reader::plain(text.slice(..), tab_width),
        0..text.len_lines(),
    )
    .into_iter()
    .map(|lines| (*lines.start(), *lines.end()))
    .collect()
}

fn sorted(mut blocks: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    blocks.sort_unstable();
    blocks
}

#[test]
fn braces_close_on_the_line_after_their_body() {
    let source = "fn f() {\n    if a {\n        b();\n    } else {\n        c();\n    }\n}\nnext\n";
    assert_eq!(sorted(scan(source, 4)), [(0, 6), (1, 3), (3, 5)]);
}

#[test]
fn lua_end_closes_and_words_starting_with_end_do_not() {
    let source = "function f()\n  if a then\n    b()\n  end\nend\nx = 1\n";
    assert_eq!(sorted(scan(source, 4)), [(0, 4), (1, 3)]);
    let source = "do\n  b()\nending()\n";
    assert_eq!(scan(source, 4), [(0, 1)]);
}

#[test]
fn python_blocks_end_at_their_last_deeper_line() {
    let source = "class A:\n    def f(self):\n        return 1\n\n    def g(self):\n        pass\n\n\nx = A()\n";
    assert_eq!(sorted(scan(source, 4)), [(0, 5), (1, 2), (4, 5)]);
}

#[test]
fn blank_lines_inside_count_and_trailing_ones_do_not() {
    let source = "a:\n  b\n\n  c\n\nd\n";
    assert_eq!(scan(source, 4), [(0, 3)]);
}

#[test]
fn tabs_reach_the_next_tab_stop() {
    let text = Rope::from_str("\tx\n  \ty\n    z\n");
    let widths = |tab| {
        (0..3)
            .map(|line| indent_width(text.slice(..), line, tab))
            .collect::<Vec<_>>()
    };
    assert_eq!(widths(4), [Some(4), Some(4), Some(4)]);
    assert_eq!(widths(8), [Some(8), Some(8), Some(4)]);
    let source = "a\n    b\n\tc\n";
    assert_eq!(scan(source, 4), [(0, 2)]);
    assert_eq!(sorted(scan(source, 8)), [(0, 2), (1, 2)]);
}

#[test]
fn a_window_in_the_middle_finds_the_blocks_around_it() {
    let body = "    x\n".repeat(50);
    let source = format!("top\nf {{\n  g {{\n{body}  }}\n}}\nafter\n");
    let text = Rope::from_str(&source);
    let window = indent_blocks(&mut Reader::plain(text.slice(..), 4), 20..30);
    assert_eq!(window, [2..=30, 1..=30]);
    let whole = indent_blocks(&mut Reader::plain(text.slice(..), 4), 0..text.len_lines());
    assert_eq!(
        sorted(whole.iter().map(|l| (*l.start(), *l.end())).collect()),
        [(1, 54), (2, 53)]
    );
}

#[test]
fn depth_counts_distinct_line_ranges() {
    let text = Rope::from_str("a\n  b\n    c\n  d\ne\n");
    let blocks = levels(
        vec![1..=3, 0..=4, 1..=3, 0..=4, 2..=3],
        &mut Reader::plain(text.slice(..), 4),
    );
    let shown: Vec<_> = blocks
        .iter()
        .map(|block| {
            (
                *block.lines.start(),
                *block.lines.end(),
                block.depth,
                block.indent,
            )
        })
        .collect();
    assert_eq!(shown, [(0, 4, 1, 0), (1, 3, 2, 2), (2, 3, 3, 4)]);
}

#[test]
fn siblings_meeting_on_one_line_share_a_depth() {
    let text = Rope::from_str("");
    let blocks = levels(
        vec![0..=6, 1..=3, 3..=5],
        &mut Reader::plain(text.slice(..), 4),
    );
    let depths: Vec<_> = blocks.iter().map(|block| block.depth).collect();
    assert_eq!(depths, [1, 2, 2]);
}

#[test]
fn the_cursor_block_is_the_innermost_and_the_opened_one_on_a_shared_line() {
    let text = Rope::from_str("");
    let blocks = levels(
        vec![0..=6, 1..=3, 3..=5],
        &mut Reader::plain(text.slice(..), 4),
    );
    let at = |line| innermost(&blocks, line).map(|block| *block.lines.start());
    assert_eq!(at(0), Some(0));
    assert_eq!(at(1), Some(1));
    assert_eq!(at(2), Some(1));
    assert_eq!(at(3), Some(3));
    assert_eq!(at(6), Some(0));
    assert_eq!(at(7), None);
}

use std::fmt::Write as _;

use glyph_core::Edit;

type Fresh = (Vec<(usize, bool, usize)>, Vec<Vec<CodeBlock>>);

/// A document's text, tree and kept edges, edited as `Document`
/// edits them.
struct Fixture {
    text: Rope,
    syntax: Option<Syntax>,
    edges: RefCell<Edges>,
    version: u64,
}

impl Fixture {
    fn new(source: &str, tree: bool) -> Self {
        let text = Rope::from_str(source);
        let syntax = tree.then(|| {
            let mut syntax = Syntax::new(Grammar::Rust);
            syntax.set_tree(
                glyph_syntax::parse(Grammar::Rust, &text, None).unwrap_or_else(|| panic!("a tree")),
            );
            syntax
        });
        Self {
            text,
            syntax,
            edges: RefCell::default(),
            version: 0,
        }
    }

    fn edges(&self) -> BlockEdges<'_> {
        BlockEdges {
            edges: &self.edges,
            syntax: self.syntax.as_ref(),
            given: None,
            text: &self.text,
            tab_width: 4,
            version: self.version,
        }
    }

    fn kept(&self) -> usize {
        self.edges.borrow().chunks.len()
    }

    fn touch(&self, lines: Range<usize>) {
        for line in lines {
            self.edges().at(line);
        }
    }

    fn fresh(&self) -> Fresh {
        let cache = RefCell::default();
        let fresh = BlockEdges {
            edges: &cache,
            ..self.edges()
        };
        let len = self.text.len_lines();
        (
            (0..len).map(|line| fresh.at(line)).collect(),
            (0..len)
                .step_by(23)
                .map(|start| fresh.blocks(start..start + 40))
                .collect(),
        )
    }

    fn assert_fresh(&self, at: &str) {
        let (lines, blocks) = self.fresh();
        for (line, want) in lines.iter().enumerate() {
            assert_eq!(self.edges().at(line), *want, "line {line}, {at}");
        }
        for (start, want) in (0..self.text.len_lines()).step_by(23).zip(&blocks) {
            assert_eq!(
                &self.edges().blocks(start..start + 40),
                want,
                "from {start}, {at}"
            );
        }
    }

    fn edit(&mut self, edits: Vec<Edit>) {
        let before = self.text.clone();
        let changes =
            ChangeSet::from_edits(before.len_chars(), edits).unwrap_or_else(|err| panic!("{err}"));
        let tree = self
            .syntax
            .as_ref()
            .and_then(|syntax| syntax.tree().map(Tree::id));
        if let Some(syntax) = &mut self.syntax {
            syntax.edit(&glyph_syntax::input_edits(&changes, &before, syntax.tree()));
        }
        changes
            .apply(&mut self.text)
            .unwrap_or_else(|err| panic!("{err}"));
        self.edges.get_mut().edited(
            &before,
            &self.text,
            &changes,
            self.syntax.as_ref(),
            self.version,
            tree,
        );
        self.version += 1;
    }

    fn reparse(&mut self) {
        let Some(syntax) = &mut self.syntax else {
            return;
        };
        let old = syntax.tree().cloned().unwrap_or_else(|| panic!("a tree"));
        let new = glyph_syntax::parse(Grammar::Rust, &self.text, Some(&old))
            .unwrap_or_else(|| panic!("a tree"));
        let changed = glyph_syntax::changed_bytes(&old, &new);
        syntax.set_tree(new);
        self.edges.get_mut().reparsed(
            syntax,
            &self.text,
            4,
            self.version,
            Some(old.id()),
            Some(&changed),
        );
    }

    fn line_end(&self, line: usize) -> usize {
        self.text.line_to_char(line + 1) - 1
    }
}

fn functions(count: usize) -> String {
    let body = "    call(1, 2);\n".repeat(20);
    let mut out = String::new();
    for n in 0..count {
        let _ = write!(out, "fn f{n}() {{\n{body}}}\n");
    }
    out
}

#[test]
fn chunks_around_an_edit_are_kept_and_the_ones_it_reads_dropped() {
    let mut fixture = Fixture::new(&functions(14), true);
    fixture.touch(0..300);
    assert_eq!(fixture.kept(), 5);
    let at = fixture.line_end(130);
    fixture.edit(vec![Edit::insert(at, "x")]);
    assert_eq!(fixture.kept(), 4, "the chunk of line 130 dropped");
    fixture.assert_fresh("a char in line 130");
    let at = fixture.text.line_to_char(64);
    fixture.touch(0..300);
    fixture.edit(vec![Edit::insert(at, "    call(3);\n")]);
    assert_eq!(fixture.kept(), 4, "the chunk starting at line 64 dropped");
    fixture.assert_fresh("a line at line 64");
    fixture.reparse();
    fixture.assert_fresh("the new tree");
    let at = fixture.text.line_to_char(5);
    fixture.edit(vec![Edit::delete(at, fixture.text.line_to_char(6))]);
    fixture.assert_fresh("line 5 deleted");
    fixture.reparse();
    fixture.assert_fresh("the new tree");
}

#[test]
fn a_new_tree_drops_the_chunks_whose_blocks_it_moved() {
    let mut fixture = Fixture::new(&functions(14), true);
    fixture.touch(0..300);
    let at = fixture.line_end(44);
    fixture.edit(vec![Edit::insert(at, " {")]);
    fixture.assert_fresh("an opening brace");
    fixture.reparse();
    fixture.assert_fresh("the tree of the opened block");
    let at = fixture.text.line_to_char(200);
    fixture.edit(vec![Edit::insert(at, "}\n")]);
    fixture.reparse();
    fixture.assert_fresh("the tree of the closed block");
}

#[test]
fn a_dedent_cuts_a_block_far_below() {
    let source = format!("a:\n{}c\n", "    b\n".repeat(200));
    let mut fixture = Fixture::new(&source, false);
    fixture.touch(140..160);
    let at = fixture.text.line_to_char(10);
    fixture.edit(vec![Edit::delete(at, at + 4)]);
    fixture.assert_fresh("line 10 dedented");
    assert_eq!(fixture.edges().at(10), (1, true, 1));
}

#[test]
fn a_line_past_the_edit_opens_a_block() {
    let source = format!("{}{}", "a\n".repeat(100), "    b\n".repeat(100));
    let mut fixture = Fixture::new(&source, false);
    fixture.touch(0..200);
    let at = fixture.text.line_to_char(99);
    fixture.edit(vec![Edit::insert(at, "    ")]);
    fixture.assert_fresh("line 99 indented");
    let at = fixture.text.line_to_char(150);
    fixture.edit(vec![Edit::insert(at, "c\n")]);
    fixture.assert_fresh("a line at indent zero inside the block");
    let at = fixture.line_end(20);
    fixture.edit(vec![Edit::insert(at, "\n        d")]);
    fixture.assert_fresh("a deeper line under line 20");
}

#[test]
fn deeper_lines_make_the_line_above_the_edit_open_a_block() {
    let mut fixture = Fixture::new(&"a\n".repeat(200), false);
    fixture.touch(0..64);
    let at = fixture.text.line_to_char(64);
    fixture.edit(vec![Edit::insert(at, "\n    b\n")]);
    fixture.assert_fresh("deeper lines under line 63");
    assert_eq!(fixture.edges().at(63), (0, false, 1));
}

#[test]
fn an_edit_keeping_indents_keeps_every_chunk() {
    let source = format!("a:\n{}c\n", "    b\n".repeat(200));
    let mut fixture = Fixture::new(&source, false);
    fixture.touch(0..201);
    let kept = fixture.kept();
    let at = fixture.line_end(100);
    fixture.edit(vec![Edit::insert(at, "x")]);
    assert_eq!(fixture.kept(), kept);
    fixture.assert_fresh("a char");
}

#[test]
fn else_siblings_across_a_chunk_edge_stay_siblings() {
    let source = format!(
        "fn f() {{\n    if a {{\n{}    }} else {{\n{}    }}\n}}\n",
        "        x();\n".repeat(62),
        "        y();\n".repeat(6)
    );
    for tree in [true, false] {
        let mut fixture = Fixture::new(&source, tree);
        fixture.touch(60..70);
        assert!(fixture.edges().at(64).1, "siblings at line 64, tree {tree}");
        let at = fixture.line_end(66);
        fixture.edit(vec![Edit::insert(at, "x")]);
        fixture.reparse();
        fixture.assert_fresh("a char below the else");
        let at = fixture.line_end(10);
        fixture.edit(vec![Edit::insert(at, "\n        z();")]);
        fixture.reparse();
        fixture.assert_fresh("a line above the else");
        assert!(fixture.edges().at(65).1, "siblings at line 65, tree {tree}");
    }
}

#[test]
fn several_regions_map_from_the_last() {
    for tree in [true, false] {
        let mut fixture = Fixture::new(&functions(14), tree);
        fixture.touch(0..300);
        let edits = vec![
            Edit::insert(fixture.line_end(30), "\n    call(4);"),
            Edit::insert(fixture.line_end(130), "x"),
            Edit::insert(
                fixture.text.line_to_char(250),
                "    call(5);\n    call(6);\n",
            ),
        ];
        fixture.edit(edits);
        fixture.assert_fresh("three cursors");
        fixture.reparse();
        fixture.assert_fresh("the new tree");
    }
}

#[test]
fn a_version_change_outside_edited_starts_over() {
    let source = format!("a:\n{}c\n", "    b\n".repeat(200));
    let mut fixture = Fixture::new(&source, false);
    fixture.touch(0..201);
    assert!(fixture.edges.borrow().holds());
    fixture.text = Rope::from_str(&format!("a:\n{}c\n", "  b\n".repeat(150)));
    fixture.version += 1;
    fixture.assert_fresh("the text replaced");
    fixture.version += 1;
    let at = fixture.text.line_to_char(3);
    fixture.edit(vec![Edit::insert(at, "x")]);
    assert!(
        !fixture.edges.borrow().holds(),
        "an edit at another version"
    );
    fixture.assert_fresh("an edit at another version");
}

#[test]
fn chunks_read_before_the_version_is_raised_are_kept() {
    let source = format!("a:\n{}c\n", "    b\n".repeat(200));
    let mut fixture = Fixture::new(&source, false);
    fixture.touch(100..110);
    let at = fixture.line_end(105);
    fixture.edit(vec![Edit::insert(at, "x")]);
    fixture.version -= 1;
    fixture.touch(100..110);
    fixture.version += 1;
    fixture.touch(100..110);
    assert_eq!(fixture.kept(), 1);
    fixture.assert_fresh("read before and after the raise");
    fixture.version += 1;
    fixture.touch(100..110);
    assert!(
        fixture.edges.borrow().sigs.is_none() || fixture.kept() == 1,
        "a second raise without an edit starts over"
    );
}

#[test]
fn edges_survive_a_key_through_the_editor() {
    let text = format!("a:\n{}c\n", "    b\n".repeat(2000));
    for path in ["/p/a.txt", "/p/a.rs"] {
        let mut editor = Editor::new();
        let doc = editor.open_document(Rope::from_str(&text), Some(path.into()));
        let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
        for request in editor.take_requests() {
            if let crate::Request::Syntax(crate::SyntaxRequest::Parse {
                document,
                version,
                grammar,
                text,
                old,
            }) = request
            {
                let tree = glyph_syntax::parse(grammar, &text, old.as_ref())
                    .unwrap_or_else(|| panic!("a tree"));
                assert!(editor.parse_result(document, version, tree, None).is_ok());
            }
        }
        assert!(editor.set_view_size(view, 60, 120).is_ok());
        let at = editor.documents[&doc].rope.line_to_char(1051) - 1;
        assert_eq!(
            editor.set_selection(view, glyph_core::Selection::point(at)),
            Ok(())
        );
        let read = |editor: &Editor| {
            let edges = editor
                .block_edges(&editor.views[&view])
                .unwrap_or_else(|| panic!("edges"));
            for line in 1000..1100 {
                edges.at(line);
            }
            editor.documents[&doc].block_edges.borrow().built
        };
        let before = read(&editor);
        let len = editor.documents[&doc].rope.len_chars();
        let changes = ChangeSet::from_edits(len, [Edit::insert(at, "x")])
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(
            editor
                .apply(
                    view,
                    &glyph_core::Transaction::new(changes),
                    std::time::Instant::now()
                )
                .is_ok()
        );
        assert!(
            read(&editor) <= before + 1,
            "{path}: the key and its scroll rebuild the edited chunk at most"
        );
    }
}

#[test]
fn a_line_break_joined_across_a_region_counts_its_line() {
    let before = Rope::from_str("a\rX\nb");
    let after = Rope::from_str("a\r\nb");
    let region = Region {
        from: 2,
        to: 3,
        text: String::new(),
    };
    assert_eq!(
        Lines::of(&region, &before, &after),
        Some(Lines {
            start: 0,
            old_end: 1,
            new_end: 0
        })
    );
}

#[test]
fn a_signature_splice_across_a_leaf_boundary() {
    let mut sigs = Sigs::new(3000);
    let mut want: Vec<u32> = (0..3000).collect();
    for (line, &packed) in want.iter().enumerate() {
        sigs.set(line, packed);
    }
    let mut check = |sigs: &mut Sigs, lines: RangeInclusive<usize>, new: Vec<u32>| {
        assert!(sigs.splice(lines.clone(), &new));
        want.splice(lines, new);
        assert_eq!(sigs.len(), want.len());
        let all: Vec<u32> = (0..sigs.len()).filter_map(|line| sigs.get(line)).collect();
        assert_eq!(all, want);
        assert!(sigs.leaves.iter().all(|leaf| leaf.len() <= SIG_LEAF));
    };
    check(&mut sigs, 1020..=1030, vec![7, 8, 9]);
    check(&mut sigs, 1000..=1000, (0..2500).collect());
    check(&mut sigs, 10..=4000, vec![1]);
    check(&mut sigs, 0..=0, vec![5]);
    assert!(!sigs.splice(0..=sigs.len(), &[]));
    assert!(sigs.leaves.len() <= 2);
}

#[test]
fn a_splice_merges_a_small_leaf_with_a_neighbour() {
    let filled = |len: usize| {
        let mut sigs = Sigs::new(len);
        for line in 0..len {
            sigs.set(line, u32::try_from(line).unwrap_or(0));
        }
        sigs
    };
    let all =
        |sigs: &Sigs| -> Vec<u32> { (0..sigs.len()).filter_map(|line| sigs.get(line)).collect() };
    let mut sigs = filled(1500);
    assert!(sigs.splice(0..=1023, &[7; 10]));
    let mut want = vec![7; 10];
    want.extend(1024..1500);
    assert_eq!(all(&sigs), want);
    assert_eq!(sigs.leaves.len(), 1, "merged with the next leaf");
    let mut sigs = filled(1500);
    assert!(sigs.splice(1024..=1499, &[7; 10]));
    let mut want: Vec<u32> = (0..1024).collect();
    want.extend([7; 10]);
    assert_eq!(all(&sigs), want, "merged with the leaf before");
    let mut sigs = filled(1536);
    assert!(sigs.splice(0..=1023, &[7; 512]));
    assert_eq!(sigs.leaves.len(), 2, "half a leaf stays its own");
    let mut sigs = filled(1536);
    assert!(sigs.splice(0..=499, &[7]));
    assert_eq!(sigs.leaves.len(), 2, "over half a leaf stays its own");
    let last = sigs.len() - 512;
    assert!(sigs.splice(last..=sigs.len() - 1, &[8; 10]));
    assert_eq!(sigs.leaves.len(), 1, "a small last leaf merges too");
    let mut want = vec![7];
    want.extend(500..1024);
    want.extend([8; 10]);
    assert_eq!(all(&sigs), want);
    let mut sigs = filled(1500);
    assert!(sigs.splice(5..=6, &[1]));
    let mut want: Vec<u32> = (0..1500).collect();
    want.splice(5..=6, [1]);
    assert_eq!(all(&sigs), want);
}

#[test]
fn a_chunk_is_built_once() {
    let fixture = Fixture::new(&functions(14), true);
    fixture.touch(0..64);
    assert_eq!(fixture.edges.borrow().built, 1);
    fixture.touch(0..64);
    assert_eq!(fixture.edges.borrow().built, 1);
    fixture.touch(64..65);
    assert_eq!(fixture.edges.borrow().built, 2);
}

#[test]
fn turning_blocks_off_or_a_new_tab_width_drops_the_edges() {
    let mut editor = Editor::new();
    let doc = editor.open_document(Rope::from_str(&"a\n    b\n".repeat(50)), None);
    let view = editor.open_view(doc).unwrap_or_else(|err| panic!("{err}"));
    let holds = |editor: &Editor| {
        if let Some(edges) = editor.block_edges(&editor.views[&view]) {
            edges.at(10);
        }
        editor.documents[&doc].block_edges.borrow().holds()
    };
    assert!(holds(&editor));
    editor.set_code_blocks(false);
    assert!(!editor.documents[&doc].block_edges.borrow().holds());
    editor.set_code_blocks(true);
    assert!(holds(&editor));
    editor.set_tab_width(4);
    assert!(editor.documents[&doc].block_edges.borrow().holds());
    editor.set_tab_width(8);
    assert!(!editor.documents[&doc].block_edges.borrow().holds());
}

/// The boxes `line` is drawn in and those the rows above it are, from the
/// blocks over the line alone.
fn drawn_in(blocks: &[CodeBlock], line: usize) -> (usize, usize) {
    let drawn = |block: &&CodeBlock| {
        let (start, end) = (*block.lines.start(), *block.lines.end());
        let shared = start < end
            && blocks
                .iter()
                .any(|other| *other.lines.start() == end && other.depth <= block.depth);
        start <= line && line < end + usize::from(!shared)
    };
    let deepest = |above: bool| {
        blocks
            .iter()
            .filter(drawn)
            .filter(|block| !above || *block.lines.start() < line)
            .map(|block| block.depth)
            .max()
            .unwrap_or(0)
    };
    (deepest(false), deepest(true))
}

#[test]
fn a_line_lies_in_the_boxes_it_is_drawn_in() {
    let source =
        "fn f() {\n    if a {\n        b();\n    } else {\n        c();\n    }\n}\nlet x;\n";
    let fixture = Fixture::new(source, true);
    let within = |line| {
        (
            fixture.edges().depth(line),
            fixture.edges().depth_above(line),
        )
    };
    assert_eq!(
        (0..8).map(within).collect::<Vec<_>>(),
        [
            (1, 0),
            (2, 1),
            (2, 2),
            (2, 1),
            (2, 2),
            (2, 2),
            (1, 1),
            (0, 0)
        ]
    );
}

fn chunk_lines(fixture: &Fixture) -> Vec<Range<usize>> {
    let mut lines: Vec<Range<usize>> = fixture
        .edges
        .borrow()
        .chunks
        .iter()
        .map(|chunk| chunk.lines.clone())
        .collect();
    lines.sort_unstable_by_key(|lines| lines.start);
    lines
}

#[test]
fn kept_chunks_move_with_added_lines_and_new_ones_fill_the_gaps() {
    let mut fixture = Fixture::new(&functions(14), true);
    fixture.touch(0..192);
    let at = fixture.text.line_to_char(64);
    fixture.edit(vec![Edit::insert(at, "    a();\n    b();\n    c();\n")]);
    assert_eq!(chunk_lines(&fixture), [0..64, 131..195]);
    fixture.touch(129..130);
    assert_eq!(chunk_lines(&fixture), [0..64, 128..131, 131..195]);
    fixture.assert_fresh("three lines at line 64");
}

#[test]
fn same_start_blocks_nest() {
    let text = Rope::from_str("");
    let blocks = levels(vec![0..=4, 0..=2], &mut Reader::plain(text.slice(..), 4));
    let depths: Vec<_> = blocks.iter().map(|block| block.depth).collect();
    assert_eq!(depths, [1, 2]);
}

#[test]
fn a_grammar_without_blocks_gets_them_by_indentation() {
    let text = Rope::from_str("a\n    b\n    c\nd\n");
    let mut syntax = Syntax::new(Grammar::MarkdownInline);
    syntax.set_tree(
        glyph_syntax::parse(Grammar::MarkdownInline, &text, None)
            .unwrap_or_else(|| panic!("a tree")),
    );
    let cache = RefCell::default();
    let edges = BlockEdges {
        edges: &cache,
        syntax: Some(&syntax),
        given: None,
        text: &text,
        tab_width: 4,
        version: 0,
    };
    let lines: Vec<_> = edges
        .blocks(0..4)
        .into_iter()
        .map(|block| (*block.lines.start(), *block.lines.end()))
        .collect();
    assert_eq!(lines, [(0, 2)]);
}

/// Three functions, one of 700 lines from line 66 to 767, three more.
fn long_between_short() -> String {
    let long = format!("fn long() {{\n{}}}\n", "    call(1, 2);\n".repeat(700));
    [functions(3), long, functions(3)].concat()
}

impl Fixture {
    /// A new tree of the same text whose changes from the last are
    /// the bytes of `lines`, each a first and last line.
    fn renew(&mut self, lines: &[(usize, usize)]) {
        let changed: Vec<Range<usize>> = lines
            .iter()
            .map(|&(first, last)| self.text.line_to_byte(first)..self.text.line_to_byte(last + 1))
            .collect();
        let syntax = self.syntax.as_mut().unwrap_or_else(|| panic!("a tree"));
        let old = syntax.tree().map(Tree::id);
        syntax.set_tree(
            glyph_syntax::parse(Grammar::Rust, &self.text, None)
                .unwrap_or_else(|| panic!("a tree")),
        );
        self.edges
            .get_mut()
            .reparsed(syntax, &self.text, 4, self.version, old, Some(&changed));
    }
}

#[test]
fn a_new_tree_drops_only_the_chunks_its_changes_meet() {
    let touched = |fixture: &Fixture| {
        for start in [0, 64, 384, 768] {
            fixture.touch(start..start + 64);
        }
    };
    let mut fixture = Fixture::new(&long_between_short(), true);
    touched(&fixture);
    fixture.renew(&[(400, 400)]);
    assert_eq!(chunk_lines(&fixture), [0..64, 64..128, 768..832]);
    fixture.assert_fresh("line 400 changed");
    let mut fixture = Fixture::new(&long_between_short(), true);
    touched(&fixture);
    fixture.renew(&[(700, 700)]);
    assert_eq!(chunk_lines(&fixture), [0..64, 64..128, 384..448, 768..832]);
    let mut fixture = Fixture::new(&long_between_short(), true);
    touched(&fixture);
    fixture.renew(&[(100, 400), (150, 450)]);
    assert_eq!(
        chunk_lines(&fixture),
        [0..64, 768..832],
        "overlapping changes"
    );
    let mut fixture = Fixture::new(&long_between_short(), true);
    touched(&fixture);
    fixture.renew(&[(130, 130), (700, 700)]);
    assert_eq!(
        chunk_lines(&fixture),
        [0..64, 64..128, 384..448, 768..832],
        "changes far apart"
    );
    let mut fixture = Fixture::new(&long_between_short(), true);
    touched(&fixture);
    fixture.renew(&[(100, 611)]);
    assert_eq!(
        chunk_lines(&fixture),
        [0..64, 768..832],
        "as many lines as are compared"
    );
    fixture.renew(&[(100, 612)]);
    assert!(
        chunk_lines(&fixture).is_empty(),
        "more lines than are compared"
    );
    let mut fixture = Fixture::new(&long_between_short(), true);
    touched(&fixture);
    fixture.renew(&[(0, 0), (0, 0)]);
    assert_eq!(chunk_lines(&fixture), [64..128, 384..448, 768..832]);
}

#[test]
fn a_new_tree_after_one_the_edges_never_saw_drops_every_chunk() {
    let mut fixture = Fixture::new(&functions(14), true);
    fixture.touch(0..300);
    let (kept, built) = (fixture.kept(), fixture.edges.borrow().built);
    fixture.reparse();
    assert_eq!(fixture.kept(), kept, "the same text");
    fixture.touch(0..300);
    assert_eq!(fixture.edges.borrow().built, built);
    let syntax = fixture.syntax.as_ref().unwrap_or_else(|| panic!("a tree"));
    for (version, tree) in [
        (fixture.version, Some(u64::MAX)),
        (fixture.version + 5, syntax.tree().map(Tree::id)),
    ] {
        fixture.touch(0..300);
        fixture
            .edges
            .borrow_mut()
            .reparsed(syntax, &fixture.text, 4, version, tree, Some(&[]));
        assert_eq!(fixture.kept(), 0, "version {version}, tree {tree:?}");
    }
}

#[test]
fn an_indent_change_on_lines_never_read_keeps_the_chunks_around_it() {
    let source = format!("a:\n{}c\n", "    b\n".repeat(300));
    let mut fixture = Fixture::new(&source, false);
    fixture.touch(0..64);
    let at = fixture.text.line_to_char(200);
    fixture.edit(vec![Edit::insert(at, "    ")]);
    assert_eq!(fixture.kept(), 1, "deeper");
    fixture.assert_fresh("line 200 deeper");
    let away: Vec<Range<usize>> = chunk_lines(&fixture)
        .into_iter()
        .filter(|lines| !lines.contains(&200) && lines.start != 201)
        .collect();
    assert_ne!(away, Vec::<Range<usize>>::new());
    fixture.edit(vec![Edit::delete(at, at + 4)]);
    assert_eq!(chunk_lines(&fixture), away, "back");
    fixture.assert_fresh("line 200 back");
}

#[test]
fn an_indent_change_keeps_chunks_of_blocks_around_and_beside_it() {
    let source = format!(
        "{}a:\n{}{}",
        "x:\n    y\n".repeat(30),
        "    b\n".repeat(300),
        "z:\n    w\n".repeat(30)
    );
    let mut fixture = Fixture::new(&source, false);
    for start in [0, 256, 384] {
        fixture.touch(start..start + 64);
    }
    let at = fixture.text.line_to_char(200);
    fixture.edit(vec![Edit::insert(at, "    ")]);
    assert_eq!(chunk_lines(&fixture), [0..64, 256..320, 384..448]);
    fixture.assert_fresh("line 200 deeper");
}

#[test]
fn a_tab_typed_over_spaces_keeps_its_width() {
    let source = format!("a:\n{}c\n", "    b\n".repeat(20));
    let mut fixture = Fixture::new(&source, false);
    fixture.touch(0..22);
    let at = fixture.text.line_to_char(10);
    fixture.edit(vec![Edit::replace(at, at + 4, "\t")]);
    fixture.assert_fresh("line 10 indented by a tab");
}

#[test]
fn a_block_opened_on_the_last_changed_line_drops_the_chunk_it_ends_in() {
    let mut fixture = Fixture::new(&"const A: u8 = 1;\n".repeat(200), true);
    let (open, close) = (
        fixture.text.line_to_char(50),
        fixture.text.line_to_char(100),
    );
    fixture.edit(vec![
        Edit::insert(open, "mod m {\n"),
        Edit::insert(close, "}\n"),
    ]);
    fixture.touch(0..200);
    fixture.renew(&[(50, 50)]);
    fixture.assert_fresh("the module of lines 50 to 101");
}

#[test]
fn a_splice_of_another_length_moves_the_lines_after_it() {
    let mut sigs = Sigs::new(10);
    for line in 0..10 {
        sigs.set(line, u32::try_from(line).unwrap_or(0));
    }
    assert!(sigs.splice(2..=3, &[20, 21, 22, 23, 24, 25]));
    let all: Vec<u32> = (0..sigs.len()).filter_map(|line| sigs.get(line)).collect();
    assert_eq!(all, [0, 1, 20, 21, 22, 23, 24, 25, 4, 5, 6, 7, 8, 9]);
}

#[test]
fn a_block_ending_where_a_deeper_one_starts_has_no_drawn_end() {
    assert_eq!(drawn_end(&(0..=3), 1, Some(2)), None);
    assert_eq!(drawn_end(&(0..=3), 1, Some(1)), Some(2));
    assert_eq!(drawn_end(&(0..=3), 1, None), Some(3));
}

#[test]
fn a_bracket_closed_on_the_next_line_is_no_block() {
    assert_eq!(scan("f() {\n}\n", 4), []);
}

#[test]
fn a_kept_scan_state_survives_a_splice_keeping_every_signature() {
    let mut sigs = Sigs::new(600);
    for line in 0..600 {
        sigs.set(line, 8);
    }
    for line in [256, 512] {
        sigs.held.insert(
            line,
            Held {
                open: Vec::new(),
                previous: line - 1,
            },
        );
    }
    assert!(sigs.splice(300..=300, &[8]));
    assert_eq!(sigs.held.keys().copied().collect::<Vec<_>>(), [256, 512]);
    assert!(sigs.splice(300..=300, &[10]));
    assert_eq!(sigs.held.keys().copied().collect::<Vec<_>>(), [256]);
    assert!(sigs.splice(256..=256, &[10]));
    assert_eq!(sigs.held.keys().copied().collect::<Vec<_>>(), [256]);
}

#[test]
fn a_scan_resumes_from_a_kept_state_in_a_file_indented_throughout() {
    let body = format!("    f:\n{}    }}\n", "        g\n".repeat(30));
    let fixture = Fixture::new(&body.repeat(40), false);
    let far = fixture.text.len_lines() - 50;
    fixture.edges().blocks(far..far + 40);
    let held = fixture
        .edges
        .borrow()
        .sigs
        .as_ref()
        .map_or(0, |sigs| sigs.held.len());
    assert_eq!(held, far / HELD_EVERY);
    fixture.assert_fresh("indented throughout");
}

/// A line of the generated texts: its indent in steps of four, whether
/// it closes a block, whether it is blank.
type GenLine = (usize, bool, bool);

fn gen_text(lines: &[GenLine], wrapped: bool) -> String {
    lines.iter().map(|&line| gen_line(line, wrapped)).collect()
}

fn gen_line((depth, closes, blank): GenLine, wrapped: bool) -> String {
    if blank {
        return "\n".to_owned();
    }
    let depth = depth + usize::from(wrapped);
    format!(
        "{}{}\n",
        "    ".repeat(depth),
        if closes { "}" } else { "x" }
    )
}

#[derive(Debug, Clone)]
enum GenOp {
    Look(usize),
    Replace(usize, GenLine),
    Insert(usize, Vec<GenLine>),
    Delete(usize, usize),
}

fn gen_line_strategy() -> impl proptest::strategy::Strategy<Value = GenLine> {
    (
        0usize..5,
        proptest::bool::weighted(0.15),
        proptest::bool::weighted(0.1),
    )
}

fn gen_op_strategy() -> impl proptest::strategy::Strategy<Value = GenOp> {
    use proptest::prelude::*;
    prop_oneof![
        3 => (0usize..1000).prop_map(GenOp::Look),
        2 => (0usize..1000, gen_line_strategy()).prop_map(|(at, line)| GenOp::Replace(at, line)),
        1 => (0usize..1000, proptest::collection::vec(gen_line_strategy(), 1..4))
            .prop_map(|(at, lines)| GenOp::Insert(at, lines)),
        1 => (0usize..1000, 1usize..4).prop_map(|(at, count)| GenOp::Delete(at, count)),
    ]
}

fn unbounded(text: &Rope, lines: Range<usize>) -> Vec<CodeBlock> {
    let ranges = indent_blocks(&mut Reader::plain(text.slice(..), 4), lines);
    levels(ranges, &mut Reader::plain(text.slice(..), 4))
}

impl Fixture {
    fn line_chars(&self, line: usize) -> Range<usize> {
        let len = self.text.len_lines();
        let start = self.text.line_to_char(line.min(len - 1));
        let end = self.text.line_to_char((line + 1).min(len));
        start..end
    }

    fn apply_gen(&mut self, op: &GenOp, wrapped: bool) -> Option<usize> {
        let lines = self.text.len_lines() - 1;
        match op {
            GenOp::Look(at) => return Some(at % lines.max(1)),
            GenOp::Replace(at, line) => {
                let chars = self.line_chars(at % lines.max(1));
                self.edit(vec![Edit::replace(
                    chars.start,
                    chars.end,
                    gen_line(*line, wrapped),
                )]);
            }
            GenOp::Insert(at, new) => {
                let chars = self.line_chars(at % lines.max(1));
                self.edit(vec![Edit::insert(chars.start, gen_text(new, wrapped))]);
            }
            GenOp::Delete(at, count) => {
                if lines > *count {
                    let first = at % (lines - count);
                    let (from, to) = (
                        self.text.line_to_char(first),
                        self.text.line_to_char(first + count),
                    );
                    self.edit(vec![Edit::delete(from, to)]);
                }
            }
        }
        None
    }
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

    #[test]
    fn kept_scan_states_find_the_blocks_of_an_unbounded_scan(
        lines in proptest::collection::vec(gen_line_strategy(), 300..900),
        wrapped in proptest::bool::ANY,
        ops in proptest::collection::vec(gen_op_strategy(), 1..24),
    ) {
        let mut fixture = Fixture::new(&gen_text(&lines, wrapped), false);
        for op in &ops {
            let look = fixture.apply_gen(op, wrapped);
            let mut starts = vec![fixture.text.len_lines() / 2];
            starts.extend(look);
            for start in starts {
                let window = start..start + 40;
                proptest::prop_assert_eq!(
                    fixture.edges().blocks(window.clone()),
                    unbounded(&fixture.text, window),
                    "from {} after {:?}", start, op
                );
                for line in (start..start + 40).filter(|&line| line < fixture.text.len_lines()) {
                    let (edges, alone) = (fixture.edges(), fixture.edges().blocks(line..line + 1));
                    proptest::prop_assert_eq!(
                        (edges.depth(line), edges.depth_above(line)),
                        drawn_in(&alone, line),
                        "line {} after {:?}", line, op
                    );
                }
            }
        }
        let len = fixture.text.len_lines();
        for start in (0..len).step_by(97) {
            let window = start..start + 40;
            proptest::prop_assert_eq!(
                fixture.edges().blocks(window.clone()),
                unbounded(&fixture.text, window),
                "from {} at the end", start
            );
        }
    }
}

#[test]
fn a_scan_starts_at_the_nearest_kept_state() {
    let text = Rope::from_str(&"    f:\n        g\n".repeat(600));
    let mut sigs = Sigs::new(text.len_lines());
    let mut reader = Reader {
        text: text.slice(..),
        tab_width: 4,
        sigs: Some(&mut sigs),
    };
    assert_eq!(resume(&mut reader, 1100).0, 0);
    indent_blocks(&mut reader, 1100..1110);
    assert_eq!(resume(&mut reader, 1100).0, 1024);
}

#[test]
fn blocks_of_one_line_end_with_the_block_they_are_last_in() {
    let chunk = Chunk::new(0..6, vec![0..=2, 1..=1, 2..=2, 3..=4, 4..=4, 5..=5]);
    assert_eq!(chunk.starts, [0, 1, 2, 3, 4, 5]);
    assert_eq!(chunk.ends, [1, 2, 2, 4, 4, 5]);
    assert_eq!(chunk.siblings, [2, 3, 5]);
}

#[test]
fn a_block_of_one_line_and_one_that_starts_there_lie_in_each_other() {
    let chunk = Chunk::new(0..4, vec![0..=3, 0..=0]);
    assert_eq!(chunk.starts, [0, 0]);
    assert_eq!(chunk.ends, [0, 3]);
}
