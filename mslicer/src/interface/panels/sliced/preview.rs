use common::units::Milimeter;
use egui::{
    Align, Color32, Frame, Layout, Rect, Sense, Slider, StrokeKind, Vec2, Widget,
    style::HandleShape,
};
use egui_wgpu::Callback;
use nalgebra::Vector2;

use crate::{
    core::{
        config::sliced::{SlicePreviewCoordinateSpace, SlicePreviewView, SlicedConfig},
        slice::{annotations::ISLAND_COLOR, result::SliceResult},
    },
    render::slice_preview::SlicePreviewRenderCallback,
};

pub fn slice_preview(ui: &mut egui::Ui, result: &mut SliceResult, sliced: &SlicedConfig) {
    // Some printers have non square pixels, this option
    // allows you to select between seeing each pixel as a
    // square or as the actual shape on the printer.
    let platform = result.config.platform_resolution;
    let pixel_aspect = match sliced.coordinate_space {
        SlicePreviewCoordinateSpace::ScreenSpace => 1.0,
        SlicePreviewCoordinateSpace::WorldSpace => {
            let platform_size = (result.config.platform_size.xy()).map(|x| x.get::<Milimeter>());
            let aspect = platform.cast::<f32>().component_div(&platform_size);
            (aspect.y / aspect.x).recip()
        }
    };

    let flip = matches!(sliced.view, SlicePreviewView::Screen);
    let multisample = sliced.multisample;
    let rotation = sliced.rotation.to_radians();

    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        layer_slider(ui, result);

        let state = &mut result.layer_preview;
        let available_size = ui.available_size() - Vec2::new(5.0, 5.0);
        let [width, height] = *platform.as_ref();

        Frame::canvas(ui.style())
            .fill(ui.style().visuals.panel_fill)
            .show(ui, |ui| {
                let (rect, response) = ui.allocate_exact_size(
                    Vec2::new(available_size.x, available_size.y),
                    Sense::drag(),
                );

                let drag = response.drag_delta();
                let aspect = rect.width() / rect.height() * height as f32 / width as f32;
                let preview_scale = state.scale.powi(2);
                state.offset.x -= drag.x / rect.width() * width as f32 / preview_scale * aspect;
                state.offset.y += drag.y / rect.height() * height as f32 / preview_scale;

                if let Some(pointer) = response.hover_pos()
                    && rect.contains(pointer)
                {
                    let dimensions = Vec2::new(width as f32, height as f32);
                    let aspect = rect.width() / rect.height() * dimensions.y / dimensions.x;

                    let scroll = ui.input(|x| x.smooth_scroll_delta);
                    state.scale = (state.scale + scroll.y * 0.01).clamp(0.5, 10.0);

                    if scroll.y != 0.0 {
                        // Scale around the cursor, not the center of the layer
                        let t = (pointer - rect.min) / (rect.max - rect.min) - Vec2::splat(0.5);
                        let delta = (t * Vec2::new(aspect, 1.0) * dimensions)
                            * (preview_scale.recip() - state.scale.powi(-2));
                        state.offset.x += delta.x;
                        state.offset.y -= delta.y;
                    }
                }

                let mut scale = Vector2::repeat(state.scale.powi(2));
                flip.then(|| scale.y *= -1.0);

                state.layer = state.layer.clamp(1, result.layers.len());
                let new_preview = if ui.is_rect_visible(rect)
                    && (state.last_layer != state.layer || result.annotations.take_updated())
                {
                    state.last_layer = state.layer;

                    let layer_idx = state.layer - 1;
                    let layer = result.layers[layer_idx].data.clone();
                    let annotations = result.annotations.lock().get_layer(layer_idx);

                    Some((layer, annotations))
                } else {
                    None
                };

                let callback = Callback::new_paint_callback(
                    rect,
                    SlicePreviewRenderCallback {
                        dimensions: platform,
                        offset: state.offset,
                        rotation,
                        aspect: rect.width() / rect.height(),
                        pixel_aspect,
                        scale,
                        new_preview,
                        multisample,
                    },
                );
                ui.painter().add(callback);
            });
    });
}

fn layer_slider(ui: &mut egui::Ui, result: &mut SliceResult) {
    ui.spacing_mut().slider_width = ui.available_size().y;

    let layer_count = result.layers.len();
    let state = &mut result.layer_preview;

    let slider = Slider::new(&mut state.layer, 1..=layer_count)
        .vertical()
        .handle_shape(HandleShape::Rect { aspect_ratio: 1.0 })
        .show_value(false)
        .ui(ui);

    let painter = ui.painter_at(slider.rect);
    let slice = slider.rect.height() / layer_count as f32;

    let visuals = ui.style().interact(&slider);
    let rail = ui.spacing().slider_rail_height;
    let handle_r = slider.rect.width() / 2.5;
    let height = slider.rect.height() - 2.0 * handle_r;
    let pos = |t: f32| slider.rect.center_bottom() - Vec2::Y * (handle_r + height * t);

    let slider_t = (state.layer - 1) as f32 / (layer_count - 1) as f32;
    let handle_inner_r = handle_r - visuals.fg_stroke.width;
    let handle_t = (handle_inner_r + visuals.expansion) / height;

    let annotations = result.annotations.lock();
    for i in 0..layer_count {
        if annotations.contains(i) {
            let t = i as f32 / (layer_count.saturating_sub(1)) as f32;
            let width = if (slider_t - t).abs() < handle_t {
                handle_inner_r * 2.0 + visuals.expansion
            } else {
                rail
            };

            let rect = Rect::from_center_size(pos(t), Vec2::new(width, slice * 2.0));
            painter.rect_filled(rect, 0, ISLAND_COLOR);
        }
    }
    drop(annotations);

    let rect = Rect::from_center_size(
        pos(slider_t),
        2.0 * Vec2::splat(handle_r + visuals.expansion),
    );
    painter.rect(
        rect,
        visuals.corner_radius,
        Color32::TRANSPARENT,
        visuals.fg_stroke,
        StrokeKind::Inside,
    );
}
