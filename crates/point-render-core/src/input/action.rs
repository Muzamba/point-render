#[derive(Debug, Clone, Copy)]
pub enum Action {
    MoveCam(CamMove),
    MoveLight(LightMove),
    SwitchLight,
    NextCamera,
    PrevCamera,
    PrintPLY,
    ToggleFlag(u32, &'static str),
    SetDebugMode(u32),
    OctreeDepthUp,
    OctreeDepthDown,
    NextPreset,
    PrevPreset,
    ToggleGlass,
    ResetAllFeatures,
    SaveBookmarkCamera,
    RestoreBookmarkCamera,
}

#[derive(Debug, Clone, Copy)]
pub enum CamMove {
    Forward,
    Backward,
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy)]
pub enum LightMove {
    Left,  // yaw
    Right, // yaw
    Up,    // pitch
    Down,  // pitch
    Forward,
    Backward,
}
