//! Headphone and keyboard media buttons (not in the mockup). Windows sends them, from wired
//! and Bluetooth headphones alike, to the app that has its media controls on, so the player
//! turns them on while something plays and off when it closes. A press becomes a
//! `Msg::MediaButton`; the screens decide what it does (`Controller::media_button`): play
//! and pause as the on-screen button, next / previous channel on live TV, the next episode
//! on a series. mpv's own media controls stay off (`media-controls=no`): they would act on
//! mpv directly, past the app's rules.

use crate::app::{Inbox, Msg};

#[cfg(windows)]
mod imp {
    use super::{Inbox, Msg};
    use windows::Foundation::TypedEventHandler;
    use windows::Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton,
        SystemMediaTransportControlsButtonPressedEventArgs,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

    pub struct MediaButtons {
        smtc: SystemMediaTransportControls,
        token: i64,
    }

    impl MediaButtons {
        /// Windows' media controls for the window `hwnd`; None when Windows refuses them.
        pub fn start(hwnd: isize, inbox: Inbox) -> Option<MediaButtons> {
            if hwnd == 0 {
                return None;
            }
            let r = (|| -> windows::core::Result<MediaButtons> {
                let interop = windows::core::factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
                let smtc: SystemMediaTransportControls = unsafe { interop.GetForWindow(HWND(hwnd as _))? };
                smtc.SetIsPlayEnabled(true)?;
                smtc.SetIsPauseEnabled(true)?;
                smtc.SetIsNextEnabled(true)?;
                smtc.SetIsPreviousEnabled(true)?;
                smtc.SetIsStopEnabled(false)?;
                let du = smtc.DisplayUpdater()?;
                du.SetType(MediaPlaybackType::Video)?;
                du.Update()?;
                let handler = TypedEventHandler::<SystemMediaTransportControls, SystemMediaTransportControlsButtonPressedEventArgs>::new(
                    move |_, args| {
                        if let Some(a) = args.as_ref() {
                            let b = a.Button()?;
                            let name = if b == SystemMediaTransportControlsButton::Play {
                                "play"
                            } else if b == SystemMediaTransportControlsButton::Pause {
                                "pause"
                            } else if b == SystemMediaTransportControlsButton::Next {
                                "next"
                            } else if b == SystemMediaTransportControlsButton::Previous {
                                "previous"
                            } else {
                                return Ok(());
                            };
                            inbox.send(Msg::MediaButton(name.to_string()));
                        }
                        Ok(())
                    },
                );
                let token = smtc.ButtonPressed(&handler)?;
                Ok(MediaButtons { smtc, token })
            })();
            match r {
                Ok(m) => Some(m),
                Err(e) => {
                    crate::log::line(&format!("media buttons: {e}"));
                    None
                }
            }
        }

        /// Something plays (or is paused): the buttons come to this app.
        pub fn set_playing(&self, playing: bool) {
            let _ = self.smtc.SetIsEnabled(true);
            let _ = self.smtc.SetPlaybackStatus(if playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused });
        }

        /// The player closed: the buttons go back to other apps.
        pub fn stopped(&self) {
            let _ = self.smtc.SetPlaybackStatus(MediaPlaybackStatus::Stopped);
            let _ = self.smtc.SetIsEnabled(false);
        }
    }

    impl Drop for MediaButtons {
        fn drop(&mut self) {
            let _ = self.smtc.RemoveButtonPressed(self.token);
            let _ = self.smtc.SetIsEnabled(false);
        }
    }
}

#[cfg(windows)]
pub use imp::MediaButtons;

/// Elsewhere there are no media controls to join.
#[cfg(not(windows))]
pub struct MediaButtons;

#[cfg(not(windows))]
impl MediaButtons {
    pub fn start(_hwnd: isize, _inbox: Inbox) -> Option<MediaButtons> {
        None
    }
    pub fn set_playing(&self, _playing: bool) {}
    pub fn stopped(&self) {}
}
