use std::{fmt::Display, str::FromStr};

use kdl::KdlEntry;

use crate::{reader::describing::Ask, EntryDescription, Reader};

impl<'a> Reader<'a, '_> {
    pub fn upcoming_arguments(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.arguments()
            .skip(self.arguments_read)
            .filter_map(|entry| entry.value().as_string())
    }

    pub fn argument(&mut self, entry: &'static EntryDescription) -> Option<String> {
        self.note(entry, Ask::Argument, false);
        self.take_argument()
    }

    pub fn argument_needed_when(
        &mut self,
        entry: &'static EntryDescription,
        is_needed: bool,
    ) -> Option<String> {
        self.note(entry, Ask::Argument, is_needed);
        self.take_argument()
    }

    pub fn required_argument(&mut self, entry: &'static EntryDescription) -> String {
        self.note(entry, Ask::Argument, true);
        let written = self.arguments().nth(self.arguments_read).is_some();

        if let Some(value) = self.take_argument() {
            value
        } else {
            if !written {
                self.reject(format!("`{}` is required", entry.name));
            }
            String::new()
        }
    }

    pub fn parsed_argument<T: FromStr>(&mut self, entry: &'static EntryDescription) -> Option<T>
    where
        T::Err: Display,
    {
        self.note(entry, Ask::Argument, false);
        self.take_parsed_argument()
    }

    pub fn required_parsed_argument<T: FromStr>(
        &mut self,
        entry: &'static EntryDescription,
    ) -> Option<T>
    where
        T::Err: Display,
    {
        self.note(entry, Ask::Argument, true);

        if self.arguments().nth(self.arguments_read).is_none() {
            self.reject(format!("`{}` is required", entry.name));
            return None;
        }

        self.take_parsed_argument()
    }

    pub fn required_parsed_argument_or_property<T: FromStr>(
        &mut self,
        entry: &'static EntryDescription,
    ) -> Option<T>
    where
        T::Err: Display,
    {
        self.note(entry, Ask::ArgumentOrProperty, true);

        let is_named = self.node.entry(entry.name).is_some();
        if !is_named && self.arguments().nth(self.arguments_read).is_none() {
            self.reject(format!("`{}` is required", entry.name));
        }

        self.take_argument_or_property_as(entry.name, Self::parse)
    }

    pub fn required_argument_or_property(&mut self, entry: &'static EntryDescription) -> String {
        self.note(entry, Ask::ArgumentOrProperty, true);

        let value = self.take_argument_or_property(entry.name);
        self.required(entry, value)
    }

    pub fn required_id_argument_or_property(&mut self, entry: &'static EntryDescription) -> String {
        self.note(entry, Ask::ArgumentOrProperty, true);
        let value = self.take_argument_or_property_as(entry.name, Self::id);
        self.required(entry, value)
    }

    fn required(&mut self, entry: &'static EntryDescription, value: Option<String>) -> String {
        if let Some(value) = value {
            value
        } else {
            self.reject(format!("`{}` is required", entry.name));
            String::new()
        }
    }

    fn take_argument(&mut self) -> Option<String> {
        let entry = self.arguments().nth(self.arguments_read)?;
        self.arguments_read += 1;
        self.string(entry)
    }

    fn take_parsed_argument<T: FromStr>(&mut self) -> Option<T>
    where
        T::Err: Display,
    {
        let entry = self.arguments().nth(self.arguments_read)?;
        self.arguments_read += 1;
        self.parse(entry)
    }

    fn take_argument_or_property(&mut self, name: &'static str) -> Option<String> {
        self.take_argument_or_property_as(name, Self::string)
    }

    fn take_argument_or_property_as<T>(
        &mut self,
        name: &'static str,
        read: fn(&mut Self, &KdlEntry) -> Option<T>,
    ) -> Option<T> {
        self.properties_read.push(name);
        let positional = self.arguments().nth(self.arguments_read);
        self.arguments_read += 1;

        match (self.node.entry(name), positional) {
            (Some(named), Some(repeat)) => {
                self.errors
                    .push(repeat.span(), format!("`{name}` is given twice"));
                read(self, named)
            }
            (Some(entry), None) | (None, Some(entry)) => read(self, entry),
            (None, None) => None,
        }
    }

    fn arguments(&self) -> impl Iterator<Item = &'a KdlEntry> {
        self.node
            .entries()
            .iter()
            .take_while(|entry| entry.name().is_none())
    }
}
