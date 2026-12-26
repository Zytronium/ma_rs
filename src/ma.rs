mod map;

// ---- Imports ----
use map::{Door, DoorState, SolidGrid, TILE_SIZE, ZoneData, MapTile, load_zone};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode, WindowResolution};
use bevy::audio::Volume;
use bevy::camera::ScalingMode;
use bevy::winit::WINIT_WINDOWS;
use winit::window::Icon;

// ---- Constants ----
const PIXEL_SCALE: f32 = 5.0;
const VIEW_HEIGHT_GAME_PX: f32 = 160.0;
const HITBOX_HALF: Vec2 = Vec2::new(14., 12.);
const HITBOX_OFFSET: Vec2 = Vec2::new(0., -28.);
const DOOR_RADIUS: f32 = TILE_SIZE * 1.5;
const ROVER_SIZE: Vec2 = Vec2::new(40. * 5., 40. * 5.);

// ---- Plugins ----
pub struct MainPlugin;

impl Plugin for MainPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(Color::BLACK));
        app.add_systems(Startup, setup);
    }
}

pub struct StartGame;

impl Plugin for StartGame {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (map::load_map, load_player_textures, load_rover_textures, game, start_music).chain());
        app.add_systems(Update, (update_doors, player_input, move_player, orientate_player, detect_triggers, transition_zones).chain());
        /* Update systems order reasoning:
         * 1. we run update_doors first so players can enter a door one frame earlier than if we updated doors after moving the player. This is a personal preference and doesn't really matter much since it's only 1 frame of difference.
         * 2. player_input comes next, before move_player since we have to record input before we can use it to move the player
         * 3. move_player is the next logical choice and should always be right after player_input
         * 4. orientate_player is the next logical choice since we just moved the player
         * 5. next, we want to detect any triggers
         * 6. finally, right after detecting triggers, we should run the transition fade if needed. This should always be right after detect_triggers, and doesn't have to be last.
         */
    }
}

// ---- Resources ----
#[derive(Resource)]
struct Transition {
    timer: Timer,
    fading_out: bool,
    target_map: String,
    target_spawn: String,
}

#[derive(Resource)]
struct PlayerTextures {
    front: Handle<Image>,
    back: Handle<Image>,
    left: Handle<Image>,
    right: Handle<Image>,
}

#[derive(Resource)]
struct RoverTextures {
    // NOTE: Will also have diagonal textures in the future
    north_driving_1: Handle<Image>,
    south_driving_1: Handle<Image>,
    west_driving_1: Handle<Image>,
    east_driving_1: Handle<Image>,
    north_driving_2: Handle<Image>,
    south_driving_2: Handle<Image>,
    west_driving_2: Handle<Image>,
    east_driving_2: Handle<Image>,
    north_empty: Handle<Image>,
    south_empty: Handle<Image>,
    west_empty: Handle<Image>,
    east_empty: Handle<Image>,
}

// ---- Components ----
#[derive(Component)]
struct Player {
    velocity: Vec2,
    // NOTE: May add health, hunger, thirst, and oxygen in future
}

#[derive(Component)]
struct Rover {
    velocity: Vec2,
    occupied: bool,
    loaded: bool,
    // NOTE: May add fuel, structural integrity, and upgrades in future
}

#[derive(Component)]
struct PlayerSpeed {
    // slow: f32,
    normal: f32,
    running: f32,
}

#[derive(Component)]
struct VehicleSpeed {
    slow: f32,
    normal: f32,
    boosting: f32,
}

#[derive(Component)]
struct Curtain;

// ---- Pre-Game Setup ----
fn setup(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: VIEW_HEIGHT_GAME_PX * PIXEL_SCALE,
            },
            ..OrthographicProjection::default_2d()
        }),
    ));

    commands.spawn((
        Curtain,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.),
            height: Val::Percent(100.),
            ..default()
        },
        BackgroundColor(Color::BLACK.with_alpha(0.)),
        GlobalZIndex(99), // Future UI overlay might be 100 if we want the overlay to go under that
        ));
}

// ---- Main Game Setup ----
fn game(mut commands: Commands, textures: Res<PlayerTextures>, zone: Res<ZoneData>) {
    let spawn_point = zone.gateway_spawn_points
        .get("player_spawn")
        .copied()
        .expect("`player_spawn` spawn point must be set.");
    let player_spawn_pos = spawn_point - HITBOX_OFFSET;

    commands.spawn((
        Sprite {
            image: textures.front.clone(),
            custom_size: Some(Vec2::new(7. * 5., 16. * 5.)),
            ..default()
        },
        Transform::from_xyz(player_spawn_pos.x, player_spawn_pos.y, 0.),
        Player { velocity: Vec2::ZERO },
        PlayerSpeed {
            normal: 250.,
            running: 400.,
        },
    ));
}

// ---- Systems ----
fn start_music(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((
        AudioPlayer::new(asset_server.load("music/chopsticks.mp3")),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.333)),
        ));
}

fn player_input(
    keys: Res<ButtonInput<KeyCode>>,
    controllers: Query<&Gamepad>,
    mut query: Query<(&mut Player, &PlayerSpeed)>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    transition: Option<Res<Transition>>,
) {
    let mut dir = Vec2::ZERO;
    let (mut player, spd) = query.single_mut().unwrap();
    let mut speed: f32 = spd.normal;
    let mut joystick_len = 0.;

    // ---- Gamepad controls ----
    if let Some(controller) = controllers.iter().next() {
        // Apply direction based on joystick direction
        let joystick = controller.left_stick();
        if joystick.length() >= 0.175 { // Deadzone
            dir += joystick;
            joystick_len = joystick.length();
        }
        dir += controller.dpad();

        // Apply running speed if left joystick button is pressed
        if controller.pressed(GamepadButton::South) {
            speed = spd.running;
        }
    }
    // Gamepad controls overrides keyboard controls. Keyboard left_shift to run can still apply while using gamepad joystick to move
    if dir.x + dir.y == 0. { // no controller-based movement detected
        // ---- Keyboard controls ----

        // Compute velocity for player (will be read in move_player() later during this frame)
        if keys.pressed(KeyCode::KeyW) { dir.y += 1. }
        if keys.pressed(KeyCode::KeyA) { dir.x -= 1. }
        if keys.pressed(KeyCode::KeyS) { dir.y -= 1. }
        if keys.pressed(KeyCode::KeyD) { dir.x += 1. }
    }

    // Apply running speed if left shift is held down
    if keys.pressed(KeyCode::ShiftLeft) { speed = spd.running }

    // Normalize direction and apply speed
    dir = dir.normalize_or_zero() * speed;
    // Multiply speed by joystick length if using controller
    if joystick_len > 0. {
        dir *= joystick_len.clamp(0.0, 1.0);
    }

    // Only apply velocity if transition is not running
    player.velocity = if transition.is_some() { Vec2::ZERO } else { dir };

    if keys.just_pressed(KeyCode::F11) {
        if let Ok(mut window) = windows.single_mut() {
            let current_mode = std::mem::replace(&mut window.mode, WindowMode::Windowed);
            window.mode = match current_mode {
                WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
                _ => WindowMode::Windowed,
            };
        }
    }

}

fn move_player(
    mut player_query: Query<(&Player, &mut Transform)>,
    mut camera_query: Query<&mut Transform, (With<Camera2d>, Without<Player>)>,
    rover_query: Query<&Transform, (With<Rover>, Without<Player>, Without<Camera2d>)>,
    solids: Res<SolidGrid>,
    time: Res<Time>,
) {
    let (player, mut player_pos) = player_query.single_mut().unwrap();
    let mut camera = camera_query.single_mut().unwrap();
    let rover_transform = rover_query.single().ok();
    let time_delta = time.delta_secs();
    let mut pos = player_pos.translation.truncate();

    // Try and see if player movement will collide
    let try_x = Vec2::new(pos.x + player.velocity.x * time_delta, pos.y);
    if !hits_wall(try_x, &solids)
        && rover_transform.map_or(true, |rover_transform| !hits_rover(try_x, rover_transform))
    {
        pos.x = try_x.x;
    }
    let try_y = Vec2::new(pos.x, pos.y + player.velocity.y * time_delta);
    if !hits_wall(try_y, &solids)
        && rover_transform.map_or(true, |rover_transform| !hits_rover(try_y, rover_transform))
    {
        pos.y = try_y.y;
    }

    // Move player
    player_pos.translation.x = pos.x;
    player_pos.translation.y = pos.y;

    // Recenter camera over player
    camera.translation.x = pos.x;
    camera.translation.y = pos.y;
}

fn orientate_player(mut query: Query<(&Player, &mut Sprite)>, textures: Res<PlayerTextures>) {
    let Ok((player, mut sprite)) = query.single_mut() else {return; };

    let target = if player.velocity.x.abs() >= player.velocity.y.abs() {
        if player.velocity.x > 0. {
            &textures.right
        } else if player.velocity.x < 0. {
            &textures.left
        } else {
            return;
        }
    } else if player.velocity.y > 0. {
        &textures.back
    } else if player.velocity.y < 0. {
        &textures.front
    } else {
        return;
    };

    if sprite.image != *target {
        sprite.image = target.clone();
    }
}

fn load_player_textures(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(PlayerTextures {
        front: asset_server.load("astronaut_front.png"),
        back: asset_server.load("astronaut_back.png"),
        left: asset_server.load("astronaut_left.png"),
        right: asset_server.load("astronaut_right.png"),
    });
}

fn load_rover_textures(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(RoverTextures {
        north_driving_1: asset_server.load("rover_driving_north_1.png"),
        south_driving_1: asset_server.load("rover_driving_south_1.png"),
        west_driving_1: asset_server.load("rover_driving_west_1.png"),
        east_driving_1: asset_server.load("rover_driving_east_1.png"),
        north_driving_2: asset_server.load("rover_driving_north_2.png"),
        south_driving_2: asset_server.load("rover_driving_south_2.png"),
        west_driving_2: asset_server.load("rover_driving_west_2.png"),
        east_driving_2: asset_server.load("rover_driving_east_2.png"),
        north_empty: asset_server.load("rover_north.png"),
        south_empty: asset_server.load("rover_south.png"),
        west_empty: asset_server.load("rover_west.png"),
        east_empty: asset_server.load("rover_east.png"),
    });
}

fn update_doors(
    time: Res<Time>,
    player_q: Query<&Transform, With<Player>>,
    mut doors: Query<(&mut Door, &mut Sprite, &Transform), Without<Player>>,
    mut solids: ResMut<SolidGrid>,
) {
    let Ok(player) = player_q.single() else { return; };
    let player_pos = player.translation.truncate();

    for (mut door, mut sprite, transform) in &mut doors {
        let near = player_pos.distance(transform.translation.truncate()) < DOOR_RADIUS;

        match door.state {
            DoorState::Closed if near => {
                door.state = DoorState::Opening;
                door.timer.reset();
                sprite.image = door.opening.clone();
            }
            DoorState::Opening => {
                door.timer.tick(time.delta());
                if door.timer.is_finished() {
                    door.state = DoorState::Open;
                    sprite.image = door.open.clone();
                    solids.0.remove(&door.cell);
                }
            }
            DoorState::Open if !near => {
                door.state = DoorState::Closing;
                door.timer.reset();
                sprite.image = door.opening.clone();
                solids.0.insert(door.cell);
            }
            DoorState::Closing => {
                door.timer.tick(time.delta());
                if door.timer.is_finished() {
                    door.state = DoorState::Closed;
                    sprite.image = door.closed.clone();
                }
            }
            _ => {}
        }
    }
}

fn hits_wall(pos: Vec2, solids: &SolidGrid) -> bool {
    let center = pos + HITBOX_OFFSET;
    let min = center - HITBOX_HALF;
    let max = center + HITBOX_HALF - Vec2::new(0.001, 0.001); // so touching an edge isn't a hit

    let (x0, x1) = ((min.x / TILE_SIZE).floor() as i32, (max.x / TILE_SIZE).floor() as i32);
    let (y0, y1) = ((min.y / TILE_SIZE).floor() as i32, (max.y / TILE_SIZE).floor() as i32);

    for cx in x0..=x1 {
        for cy in y0..=y1 {
            if solids.0.contains(&(cx, cy)) {
                return true;
            }
        }
    }
    false
}

fn hits_rover(pos: Vec2, rover_transform: &Transform) -> bool {
    let player_center = pos + HITBOX_OFFSET;
    let rover_center = rover_transform.translation.truncate();
    let rover_half = ROVER_SIZE / 2.0;
    let delta = (player_center - rover_center).abs();

    delta.x < HITBOX_HALF.x + rover_half.x
        && delta.y < HITBOX_HALF.y + rover_half.y
}

fn detect_triggers(
    mut commands: Commands,
    transition: Option<Res<Transition>>,
    players: Query<&Transform, With<Player>>,
    zone: Res<ZoneData>,
) {
    // Skip if already fading
    if transition.is_some() { return; }

    let Ok(player) = players.single() else { return; /* Maybe handle local multiplayer in the future? */ };
    let player_hitbox = player.translation.truncate() + HITBOX_OFFSET;

    for trigger in &zone.gateway_triggers {
        let gap = (player_hitbox - trigger.center).abs();
        if gap.x <= trigger.half_size.x && gap.y <= trigger.half_size.y {
            // Log trigger, even (and especially) if something's invalid and nothing's going to happen
            info!("Triggered gateway to {}", trigger.target_map);
            
            // Skip maps that don't exist
            let path = format!("assets/maps/{}.tmj", trigger.target_map);
            if !std::path::Path::new(&path).exists() { continue; }

            commands.insert_resource(Transition {
                timer: Timer::from_seconds(0.125, TimerMode::Once),
                fading_out: true,
                target_map: trigger.target_map.clone(),
                target_spawn: trigger.target_spawn.clone(),
            });
            break;
        }
    }
}

fn transition_zones(
    mut commands: Commands,
    time: Res<Time>,
    asset_server: Res<AssetServer>,
    transition: Option<ResMut<Transition>>,
    mut curtains: Query<&mut BackgroundColor, With<Curtain>>,
    mut players: Query<&mut Transform, With<Player>>,
    mut rover_query: Query<(&mut Transform, &mut Visibility, &mut Rover), (With<Rover>, Without<Player>)>,
    rover_textures: Res<RoverTextures>,
    old_tiles: Query<Entity, With<MapTile>>,
) {
    let Some(mut transition) = transition else { return; };
    let Ok(mut curtain) = curtains.single_mut() else { return; };
    let Ok(mut player) = players.single_mut() else { return; };

    transition.timer.tick(time.delta());
    let progress = transition.timer.fraction(); // 0.0 to 1.0
    let alpha = if transition.fading_out { progress } else { 1.0 - progress };
    curtain.0.set_alpha(alpha);

    if !transition.timer.is_finished() { return; } // still fading

    if !transition.fading_out {
        commands.remove_resource::<Transition>();
        return;
    }

    // Load new zone.
    let Some(next) = load_zone(&mut commands, &transition.target_map, &asset_server) else { return; };

    // Unload old zone
    for tile in &old_tiles {
        commands.entity(tile).despawn();
    }

    // Unload rover if exists (without despawning)
    if let Ok((_, mut visibility, mut rover)) = rover_query.single_mut() {
        if rover.loaded {
            println!("Unloading rover...");
            *visibility = Visibility::Hidden;
            rover.loaded = false;
        }
    }

    // Load or spawn rover
    if let Some(&rover_spawn) = next.gateway_spawn_points.get("rover_spawn") {
        // if rover already exists, load it
        if let Ok((_, mut visibility, mut rover)) = rover_query.single_mut() {
            println!("Loading rover...");
            *visibility = Visibility::Visible;
            rover.loaded = true;
        } else {
            // spawn rover
            println!("Spawning rover...");
            commands.spawn((
                Sprite {
                    image: rover_textures.east_empty.clone(),
                    custom_size: Some(Vec2::new(ROVER_SIZE.x, ROVER_SIZE.y)),
                    ..default()
                },
                Transform::from_xyz(rover_spawn.x, rover_spawn.y, -0.5),
                Rover { velocity: Vec2::ZERO, occupied: false, loaded: true },
                VehicleSpeed {
                    slow: 200.,
                    normal: 500.,
                    boosting: 750.,
                },
            ));
        }
    }


    // Find spawn point in new zone's list
    if let Some(&entrance_point) = next.gateway_spawn_points.get(&transition.target_spawn) {
        let entrance_pos = entrance_point - HITBOX_OFFSET;
        player.translation.x = entrance_pos.x;
        player.translation.y = entrance_pos.y;
    } else {
        warn!("No gateway spawn point called {}", transition.target_spawn);
    }

    // Replace old zone data
    commands.insert_resource(next);

    transition.fading_out = false; // Now fade back in
    transition.timer.reset();
}

fn set_window_icon() {
    let image = image::load_from_memory_with_format(
        include_bytes!("../assets/icon.png"),
        image::ImageFormat::Png,
    )
        .expect("Failed to load icon.png")
        .into_rgba8();

    let (width, height) = image.dimensions();
    let icon = Icon::from_rgba(image.into_raw(), width, height)
        .expect("Failed to create window icon from icon.png");

    WINIT_WINDOWS.with(|winit_windows| {
        let windows = winit_windows.borrow();
        for window in windows.windows.values() {
            window.set_window_icon(Some(icon.clone()));
        }
    });
}

// ---- Main Entry Point ----
fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Ma.rs".into(),
                        resolution: WindowResolution::new(720, 480),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                })
                .set(ImagePlugin::default_nearest()),
        )
        .add_plugins(MainPlugin)
        .add_plugins(StartGame)
        .add_systems(Startup, set_window_icon)
        .run();
}
