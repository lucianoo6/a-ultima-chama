use std::collections::HashSet;
use winit::keyboard::KeyCode;

#[derive(Default)]
pub struct Input {
    pub held: HashSet<KeyCode>,
    pub pressed: Vec<KeyCode>,
    pub scroll: f32,
    pub drag: (f32, f32),
    pub dragging: bool,
    last_cursor: Option<(f32, f32)>,
}

impl Input {
    pub fn key(&mut self, code: KeyCode, down: bool, repeat: bool) {
        if down {
            if !repeat {
                self.pressed.push(code);
            }
            self.held.insert(code);
        } else {
            self.held.remove(&code);
        }
    }
    pub fn is_down(&self, code: KeyCode) -> bool {
        self.held.contains(&code)
    }
    pub fn was_pressed(&self, code: KeyCode) -> bool {
        self.pressed.contains(&code)
    }
    pub fn cursor(&mut self, x: f32, y: f32) {
        if let Some((lx, ly)) = self.last_cursor {
            if self.dragging {
                self.drag.0 += x - lx;
                self.drag.1 += y - ly;
            }
        }
        self.last_cursor = Some((x, y));
    }
    /// Call once at the end of each frame.
    pub fn end_frame(&mut self) {
        self.pressed.clear();
        self.scroll = 0.0;
        self.drag = (0.0, 0.0);
    }
}
