# Raster Export Options

```rust
Popup::new("Raster Exposure Export", raster_export)
    .close_button(true)
    .open(&mut app.popup);

// ---

fn raster_export(app: &mut PopupApp, ui: &mut Ui) -> bool {
    grid("raster_export").show(ui, |ui| {
        ui.label("Format");
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("format")
                .selected_text("Chitu")
                .show_ui(ui, |_ui| {});
            ComboBox::from_id_salt("format_version")
                .selected_text("Encrypted")
                .show_ui(ui, |_ui| {});
            ui.take_available_width();
        });
        ui.end_row();

        ui.label("Exposure");
        ComboBox::from_id_salt("exposure")
            .selected_text("Per Layer")
            .show_ui(ui, |_ui| {});
        ui.end_row();
    });

    ui.centered_and_justified(|ui| {
        if ui.button("Export").clicked() {
            // app.tasks.add(save_file(
            //     result.config.clone(),
            //     slice_operation.preview(),
            //     format,
            //     result.slice_data(),
            // ));
        }
    });
    false
}
```
