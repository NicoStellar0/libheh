//! Games on the per-key LEDs. The logic runs here, frames are streamed, so any
//! keyboard that can show a frame can play.

use crate::{is_field, keys, state::use_app, ui::Segmented};
use gloo_timers::future::TimeoutFuture;
use heh_client::Board;
use heh_protocol::{Zone, NONE};
use leptos::{ev, prelude::*};
use std::collections::VecDeque;
use wasm_bindgen_futures::spawn_local;

type Rgb = [u8; 3];
const OFF: Rgb = [0; 3];

/// Keys as a grid, so that games can speak of neighbours.
#[derive(Clone, Debug, PartialEq)]
struct Grid {
    cols: usize,
    /// Row by row: the key covering this cell.
    cells: Vec<Option<Cell>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cell {
    key: u8,
    led: u8,
}

impl Grid {
    /// One column per key unit. Wide keys cover several cells.
    fn whole(board: &Board, layout: &[u8]) -> Self {
        let mut rows: Vec<u16> = board.visible(layout).map(|s| s.y).collect();
        rows.sort_unstable();
        rows.dedup();
        let cols = (board.size().0 as usize).div_ceil(16);
        let mut cells = vec![None; cols * rows.len()];
        for s in board.visible(layout).filter(|s| s.led != NONE) {
            for (r, y) in rows.iter().enumerate() {
                if (s.y..s.y + s.h as u16).contains(y) {
                    for (c, cell) in cells[r * cols..][..cols].iter_mut().enumerate() {
                        let middle = c as u16 * 16 + 8;
                        if (s.x..s.x + s.w as u16).contains(&middle) {
                            *cell = Some(Cell { key: s.key, led: s.led });
                        }
                    }
                }
            }
        }
        Self { cols, cells }
    }

    /// The four staggered rows from 1 to /, ten keys each.
    fn letters(board: &Board, layout: &[u8], base: &[u16]) -> Option<Self> {
        const ROWS: [[u8; 10]; 4] = [
            [0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27],
            [0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13],
            [0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33],
            [0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38],
        ];
        let find = |usage: u8| {
            let s = board.visible(layout).find(|s| base.get(s.key as usize) == Some(&(usage as u16)))?;
            (s.led != NONE).then_some(Some(Cell { key: s.key, led: s.led }))
        };
        Some(Self { cols: 10, cells: ROWS.iter().flatten().map(|u| find(*u)).collect::<Option<_>>()? })
    }

    fn rows(&self) -> usize {
        self.cells.len() / self.cols
    }

    fn around(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let (r, c) = ((i / self.cols) as i32, (i % self.cols) as i32);
        (-1..=1).flat_map(move |dr| (-1..=1).map(move |dc| (r + dr, c + dc))).filter_map(move |(y, x)| {
            let inside = (0..self.rows() as i32).contains(&y) && (0..self.cols as i32).contains(&x);
            let j = (y * self.cols as i32 + x) as usize;
            (inside && j != i).then_some(j)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Won,
    Lost,
}

struct Snake {
    grid: Grid,
    /// Head first.
    body: VecDeque<usize>,
    dir: (i32, i32),
    /// Turns typed ahead, so quick corners are not lost.
    turns: VecDeque<(i32, i32)>,
    food: usize,
    end: Option<End>,
}

impl Snake {
    fn new(grid: Grid, random: &mut dyn FnMut() -> f64) -> Self {
        let row = (grid.rows() / 2) * grid.cols;
        let body = (0..3).map(|i| row + grid.cols / 3 - i).collect();
        let mut s = Self { grid, body, dir: (0, 1), turns: VecDeque::new(), food: 0, end: None };
        s.place_food(random);
        s
    }

    fn place_food(&mut self, random: &mut dyn FnMut() -> f64) {
        let head = self.body[0];
        let free: Vec<usize> = (0..self.grid.cells.len())
            .filter(|i| self.grid.cells[*i].is_some() && !self.body.contains(i) && *i != head)
            // Food under a key the snake lies on would be hidden.
            .filter(|i| !self.body.iter().any(|b| self.grid.cells[*b] == self.grid.cells[*i]))
            .collect();
        match free.get((random() * free.len() as f64) as usize) {
            Some(f) => self.food = *f,
            None => self.end = Some(End::Won),
        }
    }

    fn turn(&mut self, dir: (i32, i32)) {
        let last = self.turns.back().copied().unwrap_or(self.dir);
        if self.turns.len() < 3 && dir != last && dir != (-last.0, -last.1) {
            self.turns.push_back(dir);
        }
    }

    fn step(&mut self, random: &mut dyn FnMut() -> f64) {
        if self.end.is_some() {
            return;
        }
        self.dir = self.turns.pop_front().unwrap_or(self.dir);
        let (rows, cols) = (self.grid.rows() as i32, self.grid.cols as i32);
        let head = self.body[0] as i32;
        // Edges wrap, and gaps between key blocks are jumped over.
        let (mut r, mut c) = (head / cols, head % cols);
        let next = loop {
            r = (r + self.dir.0).rem_euclid(rows);
            c = (c + self.dir.1).rem_euclid(cols);
            let i = (r * cols + c) as usize;
            if self.grid.cells[i].is_some() {
                break i;
            }
        };
        let ate = self.grid.cells[next] == self.grid.cells[self.food];
        if !ate {
            self.body.pop_back();
        }
        if self.body.contains(&next) {
            self.end = Some(End::Lost);
            return;
        }
        self.body.push_front(next);
        if ate {
            self.place_food(random);
        }
    }

    fn draw(&self, frame: &mut [Rgb], blink: bool) {
        let mut put = |i: usize, c: Rgb| {
            if let Some(f) = self.grid.cells[i].and_then(|k| frame.get_mut(k.led as usize)) {
                *f = c;
            }
        };
        put(self.food, if blink { [255, 30, 10] } else { [120, 10, 0] });
        for (n, b) in self.body.iter().enumerate().rev() {
            let fade = 1.0 - n as f32 / (self.body.len() as f32 + 4.0);
            put(*b, if n == 0 { [180, 255, 180] } else { [0, (200.0 * fade) as u8, (60.0 * fade) as u8] });
        }
    }
}

struct Mines {
    grid: Grid,
    /// Placed after the first move, which is therefore always safe.
    mines: Vec<bool>,
    open: Vec<bool>,
    flag: Vec<bool>,
    end: Option<End>,
}

const MINES: usize = 6;

impl Mines {
    fn new(grid: Grid) -> Self {
        let n = grid.cells.len();
        Self { grid, mines: vec![false; n], open: vec![false; n], flag: vec![false; n], end: None }
    }

    fn index(&self, key: u8) -> Option<usize> {
        self.grid.cells.iter().position(|c| c.is_some_and(|c| c.key == key))
    }

    fn count(&self, i: usize) -> usize {
        self.grid.around(i).filter(|j| self.mines[*j]).count()
    }

    fn mark(&mut self, i: usize) {
        if self.end.is_none() && !self.open[i] {
            self.flag[i] = !self.flag[i];
        }
    }

    fn reveal(&mut self, i: usize, random: &mut dyn FnMut() -> f64) {
        if self.end.is_some() || self.flag[i] || self.open[i] {
            return;
        }
        if !self.mines.contains(&true) {
            let mut free: Vec<usize> =
                (0..self.mines.len()).filter(|j| *j != i && !self.grid.around(i).any(|n| n == *j)).collect();
            for _ in 0..MINES {
                let at = ((random() * free.len() as f64) as usize).min(free.len() - 1);
                self.mines[free.swap_remove(at)] = true;
            }
        }
        if self.mines[i] {
            self.end = Some(End::Lost);
            return;
        }
        let mut queue = vec![i];
        while let Some(j) = queue.pop() {
            if self.open[j] {
                continue;
            }
            self.open[j] = true;
            self.flag[j] = false;
            if self.count(j) == 0 {
                queue.extend(self.grid.around(j));
            }
        }
        if self.open.iter().zip(&self.mines).all(|(o, m)| o != m) {
            self.end = Some(End::Won);
        }
    }

    fn draw(&self, frame: &mut [Rgb], blink: bool) {
        for (i, cell) in self.grid.cells.iter().enumerate() {
            let Some(f) = cell.and_then(|c| frame.get_mut(c.led as usize)) else { continue };
            *f = if self.end.is_some() && self.mines[i] {
                if self.end == Some(End::Won) {
                    [0, 200, 60]
                } else if blink {
                    [255, 0, 0]
                } else {
                    [90, 0, 0]
                }
            } else if self.flag[i] {
                [255, 60, 0]
            } else if self.open[i] {
                NUMBERS[self.count(i).min(5)]
            } else {
                [70, 70, 90]
            };
        }
    }
}

/// Neighbouring mines: none, 1, 2, 3, 4, 5 or more.
const NUMBERS: [Rgb; 6] = [OFF, [0, 60, 255], [0, 190, 40], [230, 190, 0], [220, 0, 200], [255, 255, 255]];

enum Game {
    Snake(Snake),
    Mines(Mines),
}

impl Game {
    fn end(&self) -> Option<End> {
        match self {
            Game::Snake(s) => s.end,
            Game::Mines(m) => m.end,
        }
    }
}

#[component]
pub fn Games() -> impl IntoView {
    let app = use_app();
    let which = RwSignal::new(0u8);
    let game = StoredValue::new_local(None::<Game>);
    let running = RwSignal::new(false);
    let status = RwSignal::new(String::new());
    let round = StoredValue::new(0u32);

    let start = move || {
        let session = app.session.get_untracked();
        let layout = app.layout.get_untracked();
        let Some(session) = session else { return };
        let mut random = js_sys::Math::random;
        let new = if which.get_untracked() == 0 {
            Game::Snake(Snake::new(Grid::whole(&session.board, &layout), &mut random))
        } else {
            let base = app.profile.with_untracked(|p| p.keymap.first().cloned().unwrap_or_default());
            match Grid::letters(&session.board, &layout, &base) {
                Some(g) => Game::Mines(Mines::new(g)),
                None => return app.fail("Minesweeper needs the keys 1 to 0, Q to P, A to ; and Z to / on layer 0."),
            }
        };
        game.set_value(Some(new));
        status.set(String::new());
        running.set(true);
        round.update_value(|r| *r += 1);
        let mine = round.get_value();
        let leds = session.caps.per_key_leds as usize;
        let Some(client) = app.client() else { return };
        spawn_local(async move {
            if let Err(e) = client.stream(true).await {
                running.set(false);
                return app.fail(e.to_string());
            }
            let mut sent: Vec<Rgb> = Vec::new();
            let mut tick = 0u32;
            // Values are gone once the page is left; that ends the loop as well.
            while round.try_get_value() == Some(mine) && running.try_get_untracked() == Some(true) {
                let mut frame = vec![OFF; leds];
                let blink = tick / 8 % 2 == 0;
                let _ = game.try_update_value(|g| match g {
                    Some(Game::Snake(s)) => {
                        // From 5 to 10 steps a second as the snake grows.
                        let every = 6u32.saturating_sub(s.body.len() as u32 / 6).max(3);
                        if tick % every == 0 {
                            s.step(&mut random);
                        }
                        s.draw(&mut frame, blink);
                        if s.end.is_some() && !blink {
                            frame.fill(OFF);
                        }
                    }
                    Some(Game::Mines(m)) => m.draw(&mut frame, blink),
                    None => {}
                });
                let text = game.try_with_value(|g| match g {
                    Some(g) => match (g.end(), g) {
                        (Some(End::Lost), _) => "Game over. Press Enter to try again.".to_string(),
                        (Some(End::Won), _) => "You won. Press Enter for another round.".to_string(),
                        (None, Game::Snake(s)) => format!("Length {}", s.body.len()),
                        (None, Game::Mines(m)) => {
                            let flags = m.flag.iter().filter(|f| **f).count();
                            format!("{MINES} mines, {flags} {}", if flags == 1 { "flag" } else { "flags" })
                        }
                    },
                    None => String::new(),
                });
                if let Some(text) = text {
                    if status.try_get_untracked().is_some_and(|s| s != text) {
                        status.set(text);
                    }
                }
                app.game_frame.set(Some(frame.clone()));
                if client.stream_frame(Zone::PerKey, &frame, &sent).await.is_err() {
                    break;
                }
                sent = frame;
                tick += 1;
                TimeoutFuture::new(33).await;
            }
            // A newer round has already taken over the lights.
            if round.try_get_value().is_none_or(|r| r == mine) {
                app.game_frame.set(None);
                let _ = client.stream(false).await;
            }
        });
    };
    let listener = window_event_listener(ev::keydown, move |e| {
        if !running.get_untracked() || is_field(e.target()) {
            return;
        }
        let code = e.code();
        if code == "Escape" {
            running.set(false);
            return;
        }
        if code == "Enter" && game.with_value(|g| g.as_ref().is_some_and(|g| g.end().is_some())) {
            e.prevent_default();
            return start();
        }
        game.update_value(|g| match g {
            Some(Game::Snake(s)) => {
                let dir = match code.as_str() {
                    "ArrowUp" => (-1, 0),
                    "ArrowDown" => (1, 0),
                    "ArrowLeft" => (0, -1),
                    "ArrowRight" => (0, 1),
                    _ => return,
                };
                e.prevent_default();
                s.turn(dir);
            }
            Some(Game::Mines(m)) if !e.repeat() => {
                let Some(usage) = keys::usage_of(&code) else { return };
                let key = app.profile.with_untracked(|p| p.keymap.first()?.iter().position(|c| *c == usage as u16));
                let Some(i) = key.and_then(|k| m.index(k as u8)) else { return };
                e.prevent_default();
                if e.shift_key() {
                    m.mark(i)
                } else {
                    m.reveal(i, &mut js_sys::Math::random)
                }
            }
            _ => {}
        });
    });
    on_cleanup(move || listener.remove());
    let blur_and_start = move |e: ev::MouseEvent| {
        use wasm_bindgen::JsCast;
        if let Some(b) = e.current_target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = b.blur();
        }
        if running.get_untracked() {
            running.set(false)
        } else {
            start()
        }
    };
    view! {
        <div class="tools">
            <Segmented
                label="Game"
                options=Signal::derive(|| vec![(0, "Snake".to_string()), (1, "Minesweeper".to_string())])
                value=which
                set=Callback::new(move |g| {
                    running.set(false);
                    which.set(g);
                })
            />
            <button type="button" class="primary" on:click=blur_and_start>
                {move || if running.get() { "Stop" } else { "Play" }}
            </button>
            <p class="status">{status}</p>
        </div>
        {move || {
            if which.get() == 0 {
                view! { <p>"Steer with the arrow keys and eat the red key. Edges wrap around. Escape stops."</p> }.into_any()
            } else {
                view! {
                    <p>"Press a key from 1 to / to open it. Shift and the key sets a flag. Colours show how many of the keys around it are mines:"</p>
                    <ul class="numbers">
                        {["1", "2", "3", "4", "5 or more"]
                            .into_iter()
                            .zip(&NUMBERS[1..])
                            .map(|(n, [r, g, b])| view! { <li style=format!("--led:rgb({r} {g} {b})")>{n}</li> })
                            .collect_view()}
                    </ul>
                }
                    .into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Board {
        Board { shapes: heh_sim::heh87::SHAPES.to_vec(), ..Default::default() }
    }
    fn letters() -> Grid {
        Grid::letters(&board(), &[0; 8], &heh_sim::heh87::KEYMAP[0].map(|c| c.0)).unwrap()
    }

    #[test]
    fn grid_covers_every_key() {
        let layout = [0; 8];
        let g = Grid::whole(&board(), &layout);
        assert_eq!((g.rows(), g.cols), (6, 19));
        let b = board();
        for s in b.visible(&layout) {
            assert!(g.cells.iter().flatten().any(|c| c.key == s.key), "{s:?} cannot be reached");
        }
    }

    #[test]
    fn snake_moves_wraps_eats_and_dies() {
        let mut zero = || 0.0;
        let mut s = Snake::new(Grid::whole(&board(), &[0; 8]), &mut zero);
        for _ in 0..200 {
            s.step(&mut zero);
        }
        assert_eq!((s.end, s.body.len()), (None, 3), "a straight line wraps for ever");
        s.turn((0, -1));
        assert!(s.turns.is_empty(), "reversing is impossible");

        s.food = {
            let mut probe = s.body[0] + 1;
            while s.grid.cells[probe].is_none() {
                probe = probe / s.grid.cols * s.grid.cols + (probe + 1) % s.grid.cols;
            }
            probe
        };
        s.step(&mut zero);
        assert_eq!(s.body.len(), 4);
    }

    #[test]
    fn first_move_is_safe_and_the_game_can_be_won() {
        let mut seed = 0.37;
        let mut random = || {
            seed = (seed * 997.0 + 0.123) % 1.0;
            seed
        };
        for first in 0..40 {
            let mut m = Mines::new(letters());
            m.reveal(first, &mut random);
            assert_ne!(m.end, Some(End::Lost));
            assert_eq!(m.mines.iter().filter(|x| **x).count(), MINES);
            for i in 0..40 {
                if !m.mines[i] {
                    m.reveal(i, &mut random);
                }
            }
            assert_eq!(m.end, Some(End::Won));
        }
    }
}
