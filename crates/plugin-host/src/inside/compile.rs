//! Makes finished code of one plugin, and ends. The compiler takes much memory and keeps it, and it's where the worst
//! holes of the engine were. So it has a program of its own, which never runs what it makes.

use std::io;

use super::walls::{self, Filter};
use super::{engine, input, other, output};
use crate::limits::MOST_CODE;
use crate::wire::{AROUND, Frame, Kind, Start, Unusable};

pub fn run() -> io::Result<()> {
    walls::begin();
    super::end_at_a_mistake();
    let (mut input, mut output) = (input(), output());
    let start: Start = serde_json::from_slice(&Frame::read(&mut *input, AROUND)?.content)?;
    let engine = engine::new().map_err(other)?;
    let mut walls = vec![walls::landlock()];
    walls.extend(walls::limit(&start));
    walls.extend(walls::shut(Filter::Compiling));
    Frame::json(Kind::Walls, 0, &walls)?.write(&mut *output)?;

    let wasm = Frame::read(&mut *input, MOST_CODE)?.content;
    let answer = match engine.precompile_module(&wasm) {
        Ok(code) => Frame::new(Kind::Code, 0, 0, code),
        Err(error) => Frame::json(Kind::Unusable, 0, &Unusable::Plugin(engine::short(&error)))?,
    };
    answer.write(&mut *output)
}
