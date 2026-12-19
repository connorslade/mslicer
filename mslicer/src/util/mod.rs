pub mod ext;
pub mod fps_tracker;
pub mod management;
pub mod misc;

pub const IMAGE_FORMATS: &[&str] = &[
    "avif", "jpg", "jpeg", "jfif", "png", "apng", "gif", "webp", "tif", "tiff", "tga", "dds",
    "bmp", "ico", "hdr", "exr", "pbm", "pam", "ppm", "pgm", "ff", "qoi", "pcx",
];

#[macro_export]
macro_rules! include_dist {
    ($name:expr) => {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../dist/", $name))
    };
}

#[macro_export]
macro_rules! reminder {
    ($message:literal) => {
        const _: () = {
            #[deprecated(note = $message)]
            const REMINDER: () = ();
            REMINDER
        };
    };
}

/// Generates a 'ref' type given an app field and it's type. This allows for
/// safely calling methods requiring an App reference on values stored in App.
#[macro_export]
macro_rules! app_ref_type {
    ($type:ident, $field:ident) => {
        concat_idents::concat_idents!(type_ref = $type, Ref {
            pub struct type_ref<'a> {
                app: &'a mut $crate::core::App,
            }

            impl $crate::core::App {
                #[inline(always)]
                pub fn $field(&mut self) -> type_ref<'_> {
                    type_ref::new(self)
                }
            }

            impl<'a> type_ref<'a> {
                pub fn new(app: &'a mut $crate::core::App) -> Self {
                    Self { app }
                }
            }

            impl<'a> std::ops::Deref for type_ref<'a> {
                type Target = $type;

                fn deref(&self) -> &Self::Target {
                    &self.app.$field
                }
            }

            impl<'a> std::ops::DerefMut for type_ref<'a> {
                fn deref_mut(&mut self) -> &mut $type {
                    &mut self.app.$field
                }
            }
        });
    };
}
