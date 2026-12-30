-- Definitions of Sea's script API for luau-lsp: completion and type checks in an editor.
-- Sea does not read this file. See "Editor support" in docs/SCRIPTING.md.
-- Name the type in a script: `init = function(ctx: SeaContext)`.

export type SeaFileEvent = { path: string, len: number, replaced: boolean }

export type SeaMatchInfo = {
    home: number?,
    away: number?,
    tournament: number?,
    stadium: number?,
    leg: number?,
    stage: number?,
    season: ("summer" | "winter")?,
    time: ("day" | "night")?,
    weather: ("fine" | "cloudy" | "rain" | "snow")?,
    grass: number?,
    pitch: number?,
    home_kit: number?,
    away_kit: number?,
    home_gk_kit: number?,
    away_gk_kit: number?,
}

export type SeaScore = {
    home: number?,
    away: number?,
    home_penalties: number?,
    away_penalties: number?,
    period: (
        "before" | "first_half" | "half_time" | "second_half" | "full_time" | "extra_first_half"
        | "extra_half_time" | "extra_second_half" | "extra_full_time" | "penalties" | "finished"
    )?,
    minute: number?,
}

export type SeaImageOptions = { x: number?, y: number?, width: number?, page: boolean? }

export type SeaSoundOptions = { volume: number? }

export type SeaRuleWhen = {
    home: number?,
    away: number?,
    tournament: number?,
    stadium: number?,
    season: ("summer" | "winter")?,
    time: ("day" | "night")?,
    stage: number?,
    competition: boolean?,
    choice: ("home" | "random" | "fixed")?,
}

export type SeaRuleSet = {
    stadium: number?,
    time: ("day" | "night")?,
    weather: ("fine" | "cloudy" | "rain" | "snow" | "rain_later" | "snow_later")?,
    season: ("summer" | "winter")?,
    grass: number?,
    pitch: number?,
    minutes: number?,
    level: number?,
    injuries: boolean?,
    extra_time: boolean?,
    penalties: boolean?,
    substitutions: number?,
    home_condition: number?,
    away_condition: number?,
    home_kit: number?,
    away_kit: number?,
    home_gk_kit: number?,
    away_gk_kit: number?,
}

export type SeaCamera = { distance: number?, height: number?, fov: number? }

export type SeaUniform = { left: number?, right: number?, uefa_armband: boolean? }

export type SeaVideoWhen = {
    tournament: number?,
    stage: number?,
    leg: number?,
    home: number?,
    away: number?,
}

export type SeaGame = {
    rule: (when: SeaRuleWhen, set: SeaRuleSet?) -> (),
    camera: (values: SeaCamera?) -> (),
    uniform: (values: SeaUniform?) -> (),
    video: (when: SeaVideoWhen, path: string?) -> (),
}

export type SeaOverlay = {
    text: (text: string?) -> (),
    image: (path: string, options: SeaImageOptions?) -> (),
    is_open: () -> boolean,
}

export type SeaSetting =
    { key: string, label: string?, type: "slider", min: number, max: number, step: number, default: number }
    | { key: string, label: string?, type: "toggle", default: boolean }
    | { key: string, label: string?, type: "choice", values: { string }, default: string }

export type SeaStore = {
    get: (key: string) -> (string | number | boolean)?,
    set: (key: string, value: (string | number | boolean)?) -> (),
}

export type SeaUI = {
    move: (file: string, target: string, x: number?, y: number?) -> (),
    scale: (file: string, target: string, x: number?, y: number?) -> (),
}

export type SeaContext = {
    ui: SeaUI,
    api: number,
    config: { [string]: any },
    log: (message: string) -> (),
    on: ((event: "file_loaded", fn: (event: SeaFileEvent) -> ()) -> ())
        & ((event: "match_info", fn: (match: SeaMatchInfo) -> ()) -> ())
        & ((event: "score", fn: (score: SeaScore) -> ()) -> ())
        & ((event: string, fn: (value: any) -> ()) -> ()),
    emit: (name: string, value: any, options: { keep: boolean? }?) -> (),
    expose: (name: string, fn: (value: any, from: string) -> any) -> (),
    call: (mod: string, name: string, value: any, fn: ((result: any, problem: string?) -> ())?) -> (),
    rewrite: (path: string, target: string?) -> (),
    shader: (name: string, file: string?) -> (),
    provide: (path: string, data: (string | buffer)?) -> (),
    served: (path: string) -> string?,
    mount: (folder: string, on: boolean) -> (),
    read: (path: string) -> string,
    toml: (path: string) -> { [string]: any },
    every: (seconds: number, fn: () -> ()) -> () -> (),
    key: (name: string, fn: (() -> ())?) -> (),
    settings: (list: { SeaSetting }, fn: ((key: string, value: any) -> ())?) -> (),
    sound: (path: string, options: SeaSoundOptions?) -> (seconds: number?) -> (),
    overlay: SeaOverlay,
    store: SeaStore,
    game: SeaGame,
}
