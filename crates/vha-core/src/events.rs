//! Typed channel names of the event bus.
//!
//! Every channel core emits, plus every loopback channel a shell bridge
//! dispatches back to core handlers, is one [`CoreEvent`] variant. A
//! consumer matching on the enum is exhaustive: a channel it does not
//! handle fails to compile instead of being dropped at runtime.

/// One channel on the event bus, identified by its wire name.
///
/// The names are the stable wire strings shared with the shells; the
/// variants add type checking on top, they do not rename anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreEvent {
  /// `[title, content, details]` error/notice dialog.
  ShowMsgDialog,
  /// `[current, total, stage, ...]` import or scan progress.
  ImportProgressUpdate,
  /// `[path]` an OS launch asked to open this hub file.
  OpenHubFileFromOs,
  /// `[finalObject, pathToFile, outputFolderPath]` hub opened/created.
  FinalObjectReturning,
  /// `[sourceIndex, sourcePath]` one input directory is now connected.
  DirectoryNowConnected,
  /// Hub open failed: the shell should fall back to the wizard.
  PleaseOpenWizard,
  /// The wizard hub name already exists: pick another one.
  PleaseFixHubName,
  /// `[settingsObject, locale]` settings snapshot from core.
  SettingsReturning,
  /// `[status]` face model status payload.
  FaceModelStatusReturning,
  /// `[payload]` slim face index payload.
  FaceIndexReturning,
  /// `[summary]` one batch mode finished (learn / assign / cleanup).
  FaceBatchResult,
  /// `[personId, faces[]]` detected faces of one person.
  FacePersonFacesReturning,
  /// `[progress]` face pack or speech model download progress.
  FaceDownloadProgress,
  /// `[index, success, renameTo, oldFileName, errMsg?]` rename reply.
  RenameFileResponse,
  /// `[element]` one hub element was deleted.
  FileDeleted,
  /// A media file (or the preferred player) could not be started.
  FileNotFound,
  /// A thumbnail file was replaced on disk.
  ThumbnailReplaced,
  /// `[count]` old generated screenshots were swept.
  NumberOfScreenshotsDeleted,
  /// A face scan finished: the shell should re-request the index.
  FaceIndexUpdated,
  /// `[done, total, fileName]` transcription queue progress.
  TranscriptionProgress,
  /// `[hash]` one queued video finished transcribing.
  TranscriptionDone,
  /// `[hash, message]` one queued video failed transcribing.
  TranscriptionError,
  /// `[done, total, fileName]` semantic index queue progress.
  SemanticProgress,
  /// `[hash]` one thumbnail's embedding was saved.
  SemanticDone,
  /// `[hash, message]` one item failed indexing, or the run aborted
  /// (empty hash on cancel or hub switch).
  SemanticError,
  /// `[done, total, fileName]` AI tagging queue progress.
  TaggingProgress,
  /// `[hash]` one thumbnail's AI tags were saved.
  TaggingDone,
  /// `[hash, message]` one item failed tagging, or the run aborted
  /// (empty hash on cancel or hub switch).
  TaggingError,
  /// `[path]` the media scan is watching this directory.
  StartedWatchingThisDir,
  /// `[path]` the media scan found all files in this directory.
  AllFilesFoundInDir,
  /// `[element]` one newly scanned video element.
  NewVideoMeta,
  /// Loopback request: the shell asks for the face index.
  FaceGetIndex,
  /// Loopback request: the shell asks for the face model status.
  FaceGetModelStatus,
}

impl CoreEvent {
  /// The wire name this event travels under.
  pub fn channel_name(&self) -> &'static str {
    match self {
      CoreEvent::ShowMsgDialog => "show-msg-dialog",
      CoreEvent::ImportProgressUpdate => "import-progress-update",
      CoreEvent::OpenHubFileFromOs => "open-hub-file-from-os",
      CoreEvent::FinalObjectReturning => "final-object-returning",
      CoreEvent::DirectoryNowConnected => "directory-now-connected",
      CoreEvent::PleaseOpenWizard => "please-open-wizard",
      CoreEvent::PleaseFixHubName => "please-fix-hub-name",
      CoreEvent::SettingsReturning => "settings-returning",
      CoreEvent::FaceModelStatusReturning => "face-model-status-returning",
      CoreEvent::FaceIndexReturning => "face-index-returning",
      CoreEvent::FaceBatchResult => "face-batch-result",
      CoreEvent::FacePersonFacesReturning => "face-person-faces-returning",
      CoreEvent::FaceDownloadProgress => "face-download-progress",
      CoreEvent::RenameFileResponse => "rename-file-response",
      CoreEvent::FileDeleted => "file-deleted",
      CoreEvent::FileNotFound => "file-not-found",
      CoreEvent::ThumbnailReplaced => "thumbnail-replaced",
      CoreEvent::NumberOfScreenshotsDeleted => "number-of-screenshots-deleted",
      CoreEvent::FaceIndexUpdated => "face-index-updated",
      CoreEvent::TranscriptionProgress => "transcription-progress",
      CoreEvent::TranscriptionDone => "transcription-done",
      CoreEvent::TranscriptionError => "transcription-error",
      CoreEvent::SemanticProgress => "semantic-progress",
      CoreEvent::SemanticDone => "semantic-done",
      CoreEvent::SemanticError => "semantic-error",
      CoreEvent::TaggingProgress => "tagging-progress",
      CoreEvent::TaggingDone => "tagging-done",
      CoreEvent::TaggingError => "tagging-error",
      CoreEvent::StartedWatchingThisDir => "started-watching-this-dir",
      CoreEvent::AllFilesFoundInDir => "all-files-found-in-dir",
      CoreEvent::NewVideoMeta => "new-video-meta",
      CoreEvent::FaceGetIndex => "face-get-index",
      CoreEvent::FaceGetModelStatus => "face-get-model-status",
    }
  }

  /// The event for a wire name, or `None` for a channel this build
  /// does not know (the caller decides whether to log and drop it).
  pub fn from_channel(channel: &str) -> Option<CoreEvent> {
    match channel {
      "show-msg-dialog" => Some(CoreEvent::ShowMsgDialog),
      "import-progress-update" => Some(CoreEvent::ImportProgressUpdate),
      "open-hub-file-from-os" => Some(CoreEvent::OpenHubFileFromOs),
      "final-object-returning" => Some(CoreEvent::FinalObjectReturning),
      "directory-now-connected" => Some(CoreEvent::DirectoryNowConnected),
      "please-open-wizard" => Some(CoreEvent::PleaseOpenWizard),
      "please-fix-hub-name" => Some(CoreEvent::PleaseFixHubName),
      "settings-returning" => Some(CoreEvent::SettingsReturning),
      "face-model-status-returning" => Some(CoreEvent::FaceModelStatusReturning),
      "face-index-returning" => Some(CoreEvent::FaceIndexReturning),
      "face-batch-result" => Some(CoreEvent::FaceBatchResult),
      "face-person-faces-returning" => Some(CoreEvent::FacePersonFacesReturning),
      "face-download-progress" => Some(CoreEvent::FaceDownloadProgress),
      "rename-file-response" => Some(CoreEvent::RenameFileResponse),
      "file-deleted" => Some(CoreEvent::FileDeleted),
      "file-not-found" => Some(CoreEvent::FileNotFound),
      "thumbnail-replaced" => Some(CoreEvent::ThumbnailReplaced),
      "number-of-screenshots-deleted" => Some(CoreEvent::NumberOfScreenshotsDeleted),
      "face-index-updated" => Some(CoreEvent::FaceIndexUpdated),
      "transcription-progress" => Some(CoreEvent::TranscriptionProgress),
      "transcription-done" => Some(CoreEvent::TranscriptionDone),
      "transcription-error" => Some(CoreEvent::TranscriptionError),
      "semantic-progress" => Some(CoreEvent::SemanticProgress),
      "semantic-done" => Some(CoreEvent::SemanticDone),
      "semantic-error" => Some(CoreEvent::SemanticError),
      "tagging-progress" => Some(CoreEvent::TaggingProgress),
      "tagging-done" => Some(CoreEvent::TaggingDone),
      "tagging-error" => Some(CoreEvent::TaggingError),
      "started-watching-this-dir" => Some(CoreEvent::StartedWatchingThisDir),
      "all-files-found-in-dir" => Some(CoreEvent::AllFilesFoundInDir),
      "new-video-meta" => Some(CoreEvent::NewVideoMeta),
      "face-get-index" => Some(CoreEvent::FaceGetIndex),
      "face-get-model-status" => Some(CoreEvent::FaceGetModelStatus),
      _ => None,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::CoreEvent;

  /// Every variant, written out in full so a new variant must be added
  /// here and round-trip through its wire name.
  const ALL: [CoreEvent; 33] = [
    CoreEvent::ShowMsgDialog,
    CoreEvent::ImportProgressUpdate,
    CoreEvent::OpenHubFileFromOs,
    CoreEvent::FinalObjectReturning,
    CoreEvent::DirectoryNowConnected,
    CoreEvent::PleaseOpenWizard,
    CoreEvent::PleaseFixHubName,
    CoreEvent::SettingsReturning,
    CoreEvent::FaceModelStatusReturning,
    CoreEvent::FaceIndexReturning,
    CoreEvent::FaceBatchResult,
    CoreEvent::FacePersonFacesReturning,
    CoreEvent::FaceDownloadProgress,
    CoreEvent::RenameFileResponse,
    CoreEvent::FileDeleted,
    CoreEvent::FileNotFound,
    CoreEvent::ThumbnailReplaced,
    CoreEvent::NumberOfScreenshotsDeleted,
    CoreEvent::FaceIndexUpdated,
    CoreEvent::TranscriptionProgress,
    CoreEvent::TranscriptionDone,
    CoreEvent::TranscriptionError,
    CoreEvent::SemanticProgress,
    CoreEvent::SemanticDone,
    CoreEvent::SemanticError,
    CoreEvent::TaggingProgress,
    CoreEvent::TaggingDone,
    CoreEvent::TaggingError,
    CoreEvent::StartedWatchingThisDir,
    CoreEvent::AllFilesFoundInDir,
    CoreEvent::NewVideoMeta,
    CoreEvent::FaceGetIndex,
    CoreEvent::FaceGetModelStatus,
  ];

  #[test]
  fn every_variant_round_trips_through_its_channel() {
    for event in ALL {
      assert_eq!(
        CoreEvent::from_channel(event.channel_name()),
        Some(event),
        "{} did not round-trip",
        event.channel_name()
      );
    }
  }

  #[test]
  fn unknown_channels_are_none() {
    assert_eq!(CoreEvent::from_channel(""), None);
    assert_eq!(CoreEvent::from_channel("not-a-channel"), None);
    // Exact wire names only: no case folding, trimming or prefix match.
    assert_eq!(CoreEvent::from_channel("show-msg-Dialog"), None);
    assert_eq!(CoreEvent::from_channel(" show-msg-dialog"), None);
    assert_eq!(CoreEvent::from_channel("show-msg-dialog-2"), None);
  }
}
