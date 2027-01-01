use tools::{
    auto_layout::AutoLayoutAnnealing, exposure_test::ExposureTest, graphics_3d::Graphics3D,
    height_map::HeightMap, image::Image, internal_exposure_test::InternalExposureTest,
    mandelbrot::Mandelbrot, phonograph_record::PhonographRecord,
    printed_circuit_board::PrintedCircuitBoard, sliced_diff::SlicedDiff, test_pattern::TestPattern,
    vector::VectorSlicer,
};

pub mod auto_layout;
#[cfg(feature = "brep")]
pub mod brep_slicer;
pub mod exposure_test;
pub mod graphics_3d;
pub mod height_map;
pub mod image;
pub mod internal_exposure_test;
pub mod mandelbrot;
pub mod phonograph_record;
pub mod printed_circuit_board;
#[cfg(feature = "experimental")]
pub mod sdf_slicer;
pub mod sliced_diff;
pub mod test_pattern;
pub mod vector_slicer;

#[derive(Default)]
pub struct Tools {
    advanced_layout: AutoLayoutAnnealing,
    exposure_test: ExposureTest,
    graphics_3d: Graphics3D,
    height_map: HeightMap,
    image: Image,
    internal_exposure_test: InternalExposureTest,
    mandelbrot: Mandelbrot,
    pattern_generator: TestPattern,
    phonograph_record: PhonographRecord,
    printed_circuit_board: PrintedCircuitBoard,
    sliced_diff: SlicedDiff,
    vector: VectorSlicer,

    #[cfg(feature = "experimental")]
    sdf_slicer: experimental::sdf::SdfSlicer,
    #[cfg(feature = "brep")]
    brep_slicer: experimental::brep::BrepSlicer,
}

// i couldn't get lifetimes working to do this with a function... so
#[macro_export]
macro_rules! generator_tool {
    ($app:expr, $tool:expr $(, $extra:expr)* $(,)?) => {{
        use clone_macro::clone;
        use image::RgbaImage;

        use common::progress::{CombinedProgress, Progress};
        use $crate::{
            core::slice::{SliceOperation, result::SliceResultBuilder},
            interface::panels::Tab,
        };

        let mut config = $app.project.slice_config();
        let operation = SliceOperation::new(Progress::new(), CombinedProgress::new(), None);
        operation.add_preview(RgbaImage::new(512, 512)); // blank preview image
        let tool = $tool.clone();
        tool.slice_config(&mut config);

        std::thread::spawn(clone!([operation], move || {
            let layers = tool.generate(&config, &operation.progress $(, $extra)*);
            SliceResultBuilder::new().finish(config, layers, &operation);
        }));
        $app.slice_operation.replace(operation);
        $app.panels.focus_tab(Tab::Sliced);
    }};
}

#[macro_export]
macro_rules! mesh_generator_tool {
    ($app:expr, $tool:expr, $name:expr) => {
        let tool = $tool.clone();
        let task = $crate::task::GenerateMesh::new($name.into(), move |progress| {
            tool.generate(progress).unwrap()
        });

        $app.tasks.add(task);
    };
}
