use std::{collections::BTreeMap, fmt::Display, str::FromStr};

use kdl::KdlEntry;

use crate::Reader;

impl<'a> Reader<'a, '_> {
    pub fn property(&mut self, name: &'static str) -> Option<String> {
        let entry = self.take_property(name)?;
        self.string(entry)
    }

    pub fn list_property(&mut self, name: &'static str) -> Vec<String> {
        self.property(name)
            .map(|value| value.split_whitespace().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    pub fn required_property(&mut self, name: &'static str) -> String {
        let Some(entry) = self.required_entry(name) else {
            return String::new();
        };

        self.string(entry).unwrap_or_default()
    }

    pub fn parsed_property<T: FromStr>(&mut self, name: &'static str) -> Option<T>
    where
        T::Err: Display,
    {
        let entry = self.take_property(name)?;
        self.parse(entry)
    }

    pub fn required_parsed_property<T: FromStr>(&mut self, name: &'static str) -> Option<T>
    where
        T::Err: Display,
    {
        let entry = self.required_entry(name)?;
        self.parse(entry)
    }

    pub fn properties(&mut self) -> BTreeMap<String, String> {
        let node = self.node;
        let mut properties = BTreeMap::new();

        for entry in node.entries() {
            let Some(name) = entry.name() else { continue };
            self.properties_read.push(name.value());

            if let Some(value) = self.string(entry) {
                properties.insert(name.value().to_owned(), value);
            }
        }

        properties
    }

    pub fn unsigned_property(&mut self, name: &'static str) -> Option<u64> {
        let entry = self.take_property(name)?;

        let Some(value) = entry.value().as_integer() else {
            self.errors
                .push(entry.span(), format!("`{name}` must be a number"));
            return None;
        };

        if value < 0 {
            self.errors
                .push(entry.span(), format!("`{name}` cannot be negative"));
            return None;
        }

        match u64::try_from(value) {
            Ok(value) => Some(value),
            Err(_) => {
                self.errors
                    .push(entry.span(), format!("`{name}` is too large"));
                None
            }
        }
    }

    pub fn flag_property(&mut self, name: &'static str) -> bool {
        self.bool_property(name).unwrap_or(false)
    }

    pub fn bool_property(&mut self, name: &'static str) -> Option<bool> {
        let entry = self.take_property(name)?;
        let value = entry.value().as_bool();

        if value.is_none() {
            self.errors
                .push(entry.span(), format!("`{name}` must be #true or #false"));
        }

        value
    }

    fn required_entry(&mut self, name: &'static str) -> Option<&'a KdlEntry> {
        let entry = self.take_property(name);

        if entry.is_none() {
            self.errors
                .push(self.node.span(), format!("property `{name}` is required"));
        }

        entry
    }

    fn take_property(&mut self, name: &'static str) -> Option<&'a KdlEntry> {
        self.properties_read.push(name);
        self.node.entry(name)
    }
}
