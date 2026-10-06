use std::collections::VecDeque;

const TAIL_LINES: usize = 20;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pipe {
    Stdout,
    Stderr,
}

#[derive(Default)]
pub struct OutputTail {
    stdout: VecDeque<String>,
    stderr: VecDeque<String>,
}

impl OutputTail {
    pub fn push(&mut self, pipe: Pipe, line: &str) {
        let kept = match pipe {
            Pipe::Stdout => &mut self.stdout,
            Pipe::Stderr => &mut self.stderr,
        };

        kept.push_back(line.to_owned());
        while kept.len() > TAIL_LINES {
            kept.pop_front();
        }
    }

    pub fn text(&self, pipe: Pipe) -> String {
        let kept = match pipe {
            Pipe::Stdout => &self.stdout,
            Pipe::Stderr => &self.stderr,
        };

        kept.iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }
}
