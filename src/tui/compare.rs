use super::{Page, Panel, Result};

impl Panel {
    pub(super) fn swap(&mut self) -> Result<()> {
        self.session.swap_sides()?;
        self.tools.reset_cursor();
        if matches!(self.tools.page, Page::Calibrate | Page::Add) {
            self.tools.back();
        }
        Ok(())
    }

    pub(super) fn poll_match(&mut self) -> Result<()> {
        self.session
            .poll_comparison(self.tools.page == Page::Compare)
    }
}
