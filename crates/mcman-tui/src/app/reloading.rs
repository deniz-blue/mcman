use mcman_editing::open::{open_pack, OpenPack};

use crate::{app::App, icons::Icon, worker::message};

impl App {
    pub(crate) fn reload_from_disk(&mut self) {
        self.jobs.busy = Some("reloading");
        let file = self.pack.file.clone();
        self.jobs.ask_then(
            move |_| async move { open_pack(file).map_err(message) },
            App::reloaded,
        );
    }

    fn reloaded(&mut self, reloaded: Result<OpenPack, String>) {
        self.jobs.busy = None;
        match reloaded {
            Ok(pack) => {
                self.adopt(pack);
                self.ui.say(Icon::Done, "reloaded");
            }
            Err(error) => self.ui.complain(error),
        }
    }

    pub(super) fn adopt(&mut self, pack: OpenPack) {
        self.back_to(0);
        self.replace_the_pack(pack);
    }

    pub(crate) fn replace_the_pack(&mut self, pack: OpenPack) {
        self.pack.document = pack.document;
        self.pack.locked = pack.locked;
        self.pack.history.clear();
        self.tree.marks.clear();
        self.tree.held = None;
        self.ui.value_menu = None;
        self.pack.disk.forget_what_was_read();
        self.identify_files();
        self.reread();
    }
}
