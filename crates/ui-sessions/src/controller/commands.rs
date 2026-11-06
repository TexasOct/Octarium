//! Composer intents are admitted and executed by Backend.
use octarium_api::commands::ExtensionAnswer;

use super::{AppContext, CommandFeedback, SessionController, SessionId};

impl SessionController {
    pub(crate) fn submit_prompt<C: AppContext>(
        &mut self,
        id: &SessionId,
        text: &str,
        cx: &mut C,
    ) -> Result<String, CommandFeedback> {
        self.submit_prompt_with_images(id, text, Vec::new(), cx)
    }
    pub(crate) fn submit_prompt_with_images<C: AppContext>(
        &mut self,
        id: &SessionId,
        text: &str,
        images: Vec<octarium_domain::session::PromptImage>,
        cx: &mut C,
    ) -> Result<String, CommandFeedback> {
        self.submit_backend_prompt(id, text, images, cx)
    }
    pub(crate) fn stop_work(&mut self, id: &SessionId) -> Result<(), CommandFeedback> {
        self.backend_stop_work(id)
    }
    pub(crate) fn respond_to_extension<C: AppContext>(
        &mut self,
        id: &SessionId,
        answer: ExtensionAnswer,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        self.respond_backend_extension(id, answer, cx)
    }
}
