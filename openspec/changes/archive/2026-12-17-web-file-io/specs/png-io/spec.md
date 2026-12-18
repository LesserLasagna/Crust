# Delta Specification: PNG I/O

## ADDED Requirements

### Requirement: Surface Parity Across Desktop, Browser WebAssembly, and CLI Byte Flows
`crust-core` PNG encoding (`to_png_bytes` / `save_png`) and decoding (`from_png_bytes` / `load_png`) SHALL uphold identical dimension bounds, color normalization, and error variants across native desktop, browser WebAssembly file pickers/drag-and-drop/downloads, and CLI/OpenAPI/MCP local path operations.

#### Scenario: Byte-level PNG decode parity for browser-supplied PNG buffers
- GIVEN PNG byte slices provided from a browser file picker or canvas drop event
- WHEN `Canvas::from_png_bytes` decodes them
- THEN valid images normalize to RGBA8 cleanly while oversized or corrupt inputs return the same `IoError` variants as `Canvas::load_png`
