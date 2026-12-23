use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{EntryDescription, KdlNamedNode, KdlRead, KdlWrite, Reader, ValueKind};

const COMMAND: EntryDescription = EntryDescription::new(
    "command",
    ValueKind::Text,
    "the program and its arguments, quoted like in a shell",
);
const DIRECTORY: EntryDescription =
    EntryDescription::new("cd", ValueKind::Text, "the folder to run it in");

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ExecuteStep {
    pub program: String,
    pub arguments: Vec<String>,
    pub directory: RelativePath,
}

impl KdlNamedNode for ExecuteStep {
    const NODE_NAME: &'static str = "execute";
    const MEANING: &'static str = "a command to run";
}

impl KdlRead for ExecuteStep {
    fn read(reader: &mut Reader) -> Self {
        let command = reader.required_argument(&COMMAND);
        let directory = reader.parsed_property(&DIRECTORY).unwrap_or_default();

        let words = match shell_words::split(&command) {
            Ok(words) => words,
            Err(_) => {
                reader.reject(format!("`{command}` has an unbalanced quote"));
                Vec::new()
            }
        };

        let mut words = words.into_iter();
        let program = words.next().unwrap_or_default();
        let arguments: Vec<String> = words.collect();

        if program.is_empty() {
            reader.reject("`execute` needs a command to run".to_owned());
        }

        Self {
            program,
            arguments,
            directory,
        }
    }
}

impl KdlWrite for ExecuteStep {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.command());

        if !self.directory.is_root() {
            node.push((DIRECTORY.name, self.directory.to_string()));
        }
    }
}

impl ExecuteStep {
    pub fn new(program: impl Into<String>, arguments: Vec<String>) -> Self {
        Self {
            program: program.into(),
            arguments,
            directory: RelativePath::root(),
        }
    }

    pub fn command(&self) -> String {
        shell_words::join(std::iter::once(&self.program).chain(&self.arguments))
    }
}
