use mcman_editing::open::OpenPack;

use crate::{
    app::{pages::PageRequest, App},
    icons::Icon,
    worker::Reply,
};

impl App {
    pub fn on_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Delivered => {}
            Reply::Apply(change) => change(self),
            Reply::Crashed(message) => {
                self.jobs.busy = None;
                self.jobs.quick_add = None;
                self.jobs.after_saving = None;
                if let Some(session) = self.session_mut() {
                    session.forget_what_was_asked_for();
                }
                self.ui.complain(format!(
                    "that failed unexpectedly, your changes are still here: {message}"
                ));
            }
            Reply::LookedUp(Ok(projects)) => {
                self.pack.looked_up.versions.extend(projects);
                self.redraw_disk();
            }
            Reply::LookedUp(Err(error)) | Reply::FilesIdentified(Err(error)) => {
                self.ui.complain(error);
            }
            Reply::FilesIdentified(Ok(found)) => self.files_identified(found),
            Reply::Described(descriptions) => {
                for key in descriptions.keys() {
                    self.pack.looked_up.lookups.remove(key);
                }
                self.pack.looked_up.descriptions.extend(descriptions);
                self.redraw_disk();
            }
            Reply::Picture(key, painted) => self.ui.pictures.arrived(key, painted),
            Reply::Listed(folder, items) => self.listed(folder, items),
            Reply::Counted(folder, count) => self.pack.disk.counted(folder, count),
            Reply::Sized(file, size) => self.sized(file, size),
            Reply::Downloaded(saved) => self.downloaded(saved),
            Reply::Play(generation, reply) => self.play_answered(generation, reply),
            Reply::Reloaded(reloaded) => self.reloaded(reloaded),
        }
    }

    pub(super) fn receive_answers(&mut self) {
        let mut asked_by_the_top_page = PageRequest::Nothing;
        if let Some((top, below)) = self.pages.split_last_mut() {
            for page in below {
                page.behaviour_mut().receive();
            }
            asked_by_the_top_page = top.behaviour_mut().receive();
        }
        self.receive_quick_add();
        self.carry_out(asked_by_the_top_page);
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
