//! Composer intents are admitted and executed by Backend.
use octarium_api::commands::ExtensionAnswer;

use super::{CommandFeedback, SessionController, SessionId};
use crate::host::SessionHost;

impl<H: SessionHost + 'static> SessionController<H> {
    pub(crate) fn submit_prompt(
        &mut self,
        id: &SessionId,
        text: &str,
    ) -> Result<String, CommandFeedback> {
        self.submit_prompt_with_images(id, text, Vec::new())
    }
    pub(crate) fn submit_prompt_with_images(
        &mut self,
        id: &SessionId,
        text: &str,
        images: Vec<octarium_domain::session::PromptImage>,
    ) -> Result<String, CommandFeedback> {
        self.submit_backend_prompt(id, text, images)
    }
    pub(crate) fn stop_work(&mut self, id: &SessionId) -> Result<(), CommandFeedback> {
        self.backend_stop_work(id)
    }
    pub(crate) fn respond_to_extension(
        &mut self,
        id: &SessionId,
        answer: ExtensionAnswer,
    ) -> Result<(), CommandFeedback> {
        self.respond_backend_extension(id, answer)
    }
}
