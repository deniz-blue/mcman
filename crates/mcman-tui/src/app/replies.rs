use crate::{
    app::{jobs::FAILED_UNEXPECTEDLY, pages::PageRequest, App},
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
                self.pack.looked_up.lookups.clear();
                self.ui.pictures.fail_the_loading();
                self.pack
                    .disk
                    .fail_the_unfinished_reads(FAILED_UNEXPECTEDLY);
                self.redraw_disk();
                self.ui.complain(format!(
                    "{FAILED_UNEXPECTEDLY}, your changes are still here: {message}"
                ));
            }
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
}
