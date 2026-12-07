use super::{GridEdge, Rgb, Stream, TerminalView, hsla, padding_background, padding_runs, vt};
use gpui::{AppContext, Entity, TestAppContext, px, size};
use GridEdge::*;
use std::rc::Rc;

type Color = Option<Rgb>;
type Screen = Vec<Vec<Color>>;

const BASE: Color = Some(Rgb(24, 87, 149));
const RED: Color = Some(Rgb(173, 55, 79));
const PURPLE: Color = Some(Rgb(105, 34, 135));
const GREEN: Color = Some(Rgb(23, 137, 92));
const YELLOW: Color = Some(Rgb(232, 174, 59));

const EDGES: [GridEdge; 4] = [Top, Bottom, Left, Right];

const PAINT_BLUE: &[u8] = b"\x1b[48;2;24;87;149m\x1b[2J\x1b[0m";
const PAINT_RED: &[u8] = b"\x1b[48;2;173;55;79m\x1b[2J\x1b[0m";

fn blue_terminal(cx: &mut TestAppContext) -> Entity<TerminalView> {
    let view = cx.new(|cx| TerminalView::attach(crate::hc::offline(), "t1".into(), (10, 6), cx));
    cx.update(|cx| TerminalView::set_padding_extension(&view, true, cx));
    view.update(cx, |view, cx| {
        view.ingest_test_output(b"\x1b[?1049h", cx);
        view.ingest_test_output(PAINT_BLUE, cx);
        view.grid.borrow_mut().frame_for_padding().unwrap();
        assert_eq!(view.program_background(), BASE);
    });
    view
}

#[gpui::test]
fn local_resize_keeps_padding_through_partial_updates_until_a_full_redraw(cx: &mut TestAppContext) {
    let view = blue_terminal(cx);
    view.update(cx, |view, cx| {
        let cell = size(px(9.), px(18.));
        view.fit(10, 6, cell, 2.);
        assert!(view.grid.borrow().padding.as_ref().unwrap().repaint.is_none());

        view.fit(20, 12, cell, 2.);
        {
            let mut grid = view.grid.borrow_mut();
            let frame = grid.frame_for_padding().unwrap();
            // The unmodified resized VT still has default cells and would lose the vote.
            assert_eq!(frame.rows[0][10].bg, None);
            assert_eq!(frame.rows[6][0].bg, None);
            assert_eq!(padding_background(&frame, Some(BASE)), None);
            let padding = grid.padding.as_ref().unwrap();
            assert_eq!(padding.repaint.as_ref().unwrap().preserved, (10, 6));
            assert_eq!(padding.choice, Some(BASE));
        }
        assert_eq!(view.program_background(), BASE);

        for row in [1, 2] {
            view.ingest_test_output(format!("\x1b[{row};1H\x1b[48;2;173;55;79m\x1b[2K\x1b[0m").as_bytes(), cx);
            let frame = view.grid.borrow_mut().frame_for_padding().unwrap();
            assert_eq!(frame.rows[row - 1][0].bg, RED);
            assert_eq!(view.program_background(), BASE);
            assert!(view.grid.borrow().padding.as_ref().unwrap().repaint.is_some());
        }

        view.ingest_test_output(PAINT_RED, cx);
        view.grid.borrow_mut().frame_for_padding().unwrap();
        assert_eq!(view.program_background(), RED);
        assert!(view.grid.borrow().padding.as_ref().unwrap().repaint.is_none());
    });
}

#[gpui::test]
fn streamed_resize_recognizes_a_full_redraw_in_the_same_batch(cx: &mut TestAppContext) {
    let view = blue_terminal(cx);
    view.update(cx, |view, cx| {
        view.grid.borrow_mut().size_control = true;
        assert!(view.ingest([
            Stream::SizeControl { cols: 20, rows: 6, leads: true },
            Stream::Data(PAINT_RED.to_vec()),
        ], cx));

        view.grid.borrow_mut().frame_for_padding().unwrap();
        assert_eq!(view.program_background(), RED);
        assert!(view.grid.borrow().padding.as_ref().unwrap().repaint.is_none());
    });
}

#[gpui::test]
fn streamed_resize_releases_padding_at_the_first_sync_end(cx: &mut TestAppContext) {
    let view = blue_terminal(cx);
    view.update(cx, |view, cx| {
        view.grid.borrow_mut().size_control = true;
        view.fit(20, 6, size(px(9.), px(18.)), 1.);
        assert_eq!(view.dimensions(), (10, 6));
        assert!(view.grid.borrow().padding.as_ref().unwrap().repaint.is_none());
        assert!(view.ingest([Stream::SizeControl { cols: 20, rows: 6, leads: true }], cx));

        view.ingest_test_output(b"\x1b[?20", cx);
        view.ingest_test_output(b"26h", cx);
        view.ingest_test_output(PAINT_RED, cx);
        let frame = view.grid.borrow_mut().frame_for_padding().unwrap();
        assert_eq!(frame.rows[0][0].bg, BASE);
        assert_eq!(view.program_background(), BASE);

        // A second synchronized update can start in the same read that ended the first.
        view.ingest_test_output(b"\x1b[?2026l\x1b[?2026h", cx);
        view.ingest_test_output(PAINT_BLUE, cx);
        let frame = view.grid.borrow_mut().frame_for_padding().unwrap();
        assert_eq!(frame.rows[0][0].bg, RED);
        assert_eq!(view.program_background(), RED);
        assert!(view.grid.borrow().padding.as_ref().unwrap().repaint.is_none());
    });
}

#[gpui::test]
fn resize_hold_expires_at_the_render_hold_deadline(cx: &mut TestAppContext) {
    let view = blue_terminal(cx);
    view.update(cx, |view, _| {
        let cell = size(px(9.), px(18.));
        view.fit(20, 12, cell, 1.);
        view.fit(8, 5, cell, 1.);
        assert!(view.grid.borrow().padding.as_ref().unwrap().repaint.is_none());
        view.fit(20, 12, cell, 1.);
        {
            let mut grid = view.grid.borrow_mut();
            let repaint = grid.padding.as_mut().unwrap().repaint.as_mut().unwrap();
            assert_eq!(repaint.preserved, (8, 5));
            repaint.deadline = std::time::Instant::now();
            grid.frame_for_padding().unwrap();
            assert!(grid.padding.as_ref().unwrap().repaint.is_none());
        }
        assert_eq!(view.program_background(), None);
    });
}

#[gpui::test]
fn resize_hold_does_not_follow_the_terminal_back_to_the_shell(cx: &mut TestAppContext) {
    let view = blue_terminal(cx);
    view.update(cx, |view, cx| {
        let cell = size(px(9.), px(18.));
        view.fit(20, 12, cell, 1.);
        assert!(view.grid.borrow().padding.as_ref().unwrap().repaint.is_some());
        view.ingest_test_output(b"\x1b[?1049l", cx);
        assert!(!view.grid.borrow_mut().frame_for_padding().unwrap().alt_screen);
        assert_eq!(view.program_background(), None);
        view.fit(40, 12, cell, 1.);
        assert!(view.grid.borrow().padding.as_ref().unwrap().repaint.is_none());
    });
}

#[gpui::test]
fn resize_does_not_hold_an_osc_11_background(cx: &mut TestAppContext) {
    let view = blue_terminal(cx);
    view.update(cx, |view, cx| {
        view.ingest_test_output(b"\x1b]11;#185795\x07\x1b[2J", cx);
        view.grid.borrow_mut().frame_for_padding().unwrap();
        assert_eq!(view.grid.borrow().padding.as_ref().unwrap().choice, Some(None));

        view.fit(20, 12, size(px(9.), px(18.)), 1.);
        assert!(view.grid.borrow().padding.as_ref().unwrap().repaint.is_none());
    });
}

fn strips(screen: &Screen, base: Color) -> [Vec<Color>; 4] {
    let frame = vt::Frame {
        rows: screen
            .iter()
            .map(|row| {
                Rc::new(
                    row.iter()
                        .map(|&bg| vt::Cell {
                            bg,
                            ..Default::default()
                        })
                        .collect(),
                )
            })
            .collect(),
        all: true,
        cursor: None,
        cursor_cell: None,
        bg: vt::theme().bg,
        alt_screen: true,
        search_spans: Vec::new(),
    };
    let (w, h) = (screen[0].len(), screen.len());
    let mut colors = [vec![None; w], vec![None; w], vec![None; h], vec![None; h]];
    padding_runs(&frame, base, |edge, cells, painted| {
        let index = EDGES.iter().position(|&e| e == edge).unwrap();
        let rgb = [BASE, RED, PURPLE, GREEN, YELLOW]
            .into_iter()
            .flatten()
            .find(|&rgb| hsla(rgb) == painted)
            .unwrap();
        colors[index][cells].fill(Some(rgb));
    });
    colors
}

#[test]
fn a_short_pill_at_either_end_of_a_top_or_bottom_bar_has_one_fill() {
    for width in [2, 3] {
        for (row, strip) in [(0, 0), (9, 1)] {
            for start in [0, 20 - width] {
                let mut screen = vec![vec![BASE; 20]; 10];
                screen[row].fill(RED);
                screen[row][start..start + width].fill(YELLOW);
                let actual = strips(&screen, BASE);
                assert_eq!(
                    actual[strip],
                    vec![RED; 20],
                    "row {row}, start {start}, width {width}"
                );
                assert_eq!([actual[2][row], actual[3][row]], [RED; 2]);
            }
        }
    }
}

#[test]
fn a_full_height_sidebar_reaches_its_margin() {
    for (col, side) in [(0, 2), (19, 3)] {
        let mut screen = vec![vec![BASE; 20]; 12];
        for row in &mut screen {
            row[col] = GREEN;
        }
        screen[5][col] = YELLOW;
        let actual = strips(&screen, BASE);
        assert_eq!(actual[side], vec![GREEN; 12]);
        assert_eq!(actual[0], vec![BASE; 20]);
        assert_eq!(actual[1], vec![BASE; 20]);
    }
}

#[test]
fn a_full_width_bar_reaches_the_margin_beside_a_sidebar() {
    for (row, strip) in [(0, 0), (11, 1)] {
        for (col, side) in [(0, 2), (19, 3)] {
            let mut screen = vec![vec![BASE; 20]; 12];
            for cells in &mut screen {
                cells[col] = GREEN;
            }
            screen[row].fill(RED);

            let mut expected_side = vec![GREEN; 12];
            expected_side[row] = RED;
            let actual = strips(&screen, BASE);
            assert_eq!(actual[strip], vec![RED; 20]);
            assert_eq!(actual[side], expected_side, "row {row}, column {col}");
        }
    }
}

#[test]
fn gaps_and_adjacent_accents_keep_edge_highlights_inside_the_grid() {
    let mut screen = vec![vec![BASE; 20]; 12];
    let gapped_edges = [BASE, None].map(|gap| {
        screen[0].fill(RED);
        screen[0][5] = gap;
        screen[0][12] = gap;
        let [top, ..] = strips(&screen, BASE);
        top
    });
    assert_eq!(gapped_edges, [vec![BASE; 20], vec![BASE; 20]]);

    screen[0].fill(RED);
    screen[0][8..10].fill(YELLOW);
    screen[0][10..12].fill(GREEN);
    assert_eq!(strips(&screen, BASE)[0], vec![BASE; 20], "adjacent accents");
}

#[test]
fn isolated_highlights_stay_inside_the_grid() {
    for base in [None, BASE] {
        let mut screen = vec![vec![base; 30]; 12];
        screen[0][..8].fill(PURPLE);
        screen[0][9..15].fill(GREEN);
        screen[0][16..22].fill(GREEN);
        screen[0][23..].fill(RED);
        screen[4][..4].fill(RED);
        screen[7][26..].fill(RED);
        screen[11][4..14].fill(YELLOW);
        assert_eq!(
            strips(&screen, base),
            [
                vec![base; 30],
                vec![base; 30],
                vec![base; 12],
                vec![base; 12],
            ]
        );
    }
}
