use std::{fmt::Display, path::PathBuf, str::FromStr};

use kdl::KdlEntry;

use crate::core::{fs::normalize_path, kdl::Reader};

impl<'a> Reader<'a, '_> {
    pub fn argument(&mut self) -> Option<String> {
        let entry = self.arguments().nth(self.arguments_read)?;
        self.arguments_read += 1;
        self.string(entry)
    }

    pub fn next_argument_is(&self, value: &str) -> bool {
        self.arguments()
            .nth(self.arguments_read)
            .and_then(|entry| entry.value().as_string())
            == Some(value)
    }

    pub fn required_argument(&mut self, what: &str) -> String {
        let written = self.arguments().nth(self.arguments_read).is_some();

        match self.argument() {
            Some(value) => value,
            None => {
                if !written {
                    let span = self.node.span();
                    self.errors.push(span, format!("`{what}` is required"));
                }
                String::new()
            }
        }
    }

    pub fn parsed_argument<T: FromStr>(&mut self) -> Option<T>
    where
        T::Err: Display,
    {
        let entry = self.arguments().nth(self.arguments_read)?;
        self.arguments_read += 1;
        self.parse(entry)
    }

    pub fn required_parsed_argument<T: FromStr>(&mut self, what: &str) -> Option<T>
    where
        T::Err: Display,
    {
        if self.arguments().nth(self.arguments_read).is_none() {
            let span = self.node.span();
            self.errors.push(span, format!("`{what}` is required"));
            return None;
        }

        self.parsed_argument()
    }

    pub fn required_path_argument(&mut self, what: &str) -> PathBuf {
        normalize_path(self.required_argument(what))
    }

    pub fn argument_or_property(&mut self, name: &'static str) -> Option<String> {
        self.properties_read.push(name);
        let positional = self.arguments().nth(self.arguments_read);
        self.arguments_read += 1;

        match (self.node.entry(name), positional) {
            (Some(named), Some(repeat)) => {
                self.errors
                    .push(repeat.span(), format!("`{name}` is given twice"));
                self.string(named)
            }
            (Some(entry), None) | (None, Some(entry)) => self.string(entry),
            (None, None) => None,
        }
    }

    pub fn required_argument_or_property(&mut self, name: &'static str) -> String {
        match self.argument_or_property(name) {
            Some(value) => value,
            None => {
                let span = self.node.span();
                self.errors.push(span, format!("`{name}` is required"));
                String::new()
            }
        }
    }

    fn arguments(&self) -> impl Iterator<Item = &'a KdlEntry> {
        self.node
            .entries()
            .iter()
            .take_while(|entry| entry.name().is_none())
    }
}
