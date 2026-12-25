//! Built-in words of the bars family.

halopdf_ui::words! {
    /// The words of the bars family; each id is prefixed by its type.
    pub struct BarWords {
        bar_tool: "bars.barTool" = "Toolbar";
        bar_options: "bars.barOptions" = "Options";
        bar_status: "bars.barStatus" = "Status";
        items_actions: "bars.itemsActions" = "Actions";
        items_more: "bars.itemsMore" = "More";
        breadcrumb_hidden: "bars.breadcrumbHidden" = "Show the whole path";
        readout_zoom: "bars.statusReadoutZoom" = "Zoom";
        readout_menu: "bars.statusReadoutMenu" = "Show";
        readout_document_sizes: "bars.statusReadoutDocumentSizes" = "Document Sizes";
        readout_document_profile: "bars.statusReadoutDocumentProfile" = "Document Profile";
        readout_document_dimensions: "bars.statusReadoutDocumentDimensions" = "Document Dimensions";
        readout_measurement_scale: "bars.statusReadoutMeasurementScale" = "Measurement Scale";
        readout_scratch_sizes: "bars.statusReadoutScratchSizes" = "Scratch Sizes";
        readout_efficiency: "bars.statusReadoutEfficiency" = "Efficiency";
        readout_timing: "bars.statusReadoutTiming" = "Timing";
        readout_current_tool: "bars.statusReadoutCurrentTool" = "Current Tool";
        readout_layer_count: "bars.statusReadoutLayerCount" = "Layer Count";
        readout_layers: count "bars.statusReadoutLayers" = "{n} Layer" | "{n} Layers";
        readout_doc_sizes: template "bars.statusReadoutDocSizes" = "Doc: {flat}/{layered}";
        readout_scratch: template "bars.statusReadoutScratch" = "Scratch: {used}/{available}";
        readout_efficiency_text: template "bars.statusReadoutEfficiencyText" = "Efficiency: {value}";
        readout_dimensions_text: template "bars.statusReadoutDimensionsText" = "{width} x {height}";
        readout_dimensions_resolution_text: template "bars.statusReadoutDimensionsResolutionText" = "{width} x {height} ({resolution} ppi)";
        readout_timing_text: template "bars.statusReadoutTimingText" = "Timing: {value}";
    }
}
