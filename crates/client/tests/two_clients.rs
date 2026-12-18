//! Two net clients on one server over real sockets: the headless
//! half of issue #22's acceptance. Both clients connect through
//! the same `NetClient` the graphical client uses, generate the
//! baseline locally, apply the baseline deltas, and must end up
//! looking at the same world; a dig held by one must appear in
//! the other's world, and held movement intent must move the
//! authoritative position the server reports back.
//!
//! What this does not prove: two graphical windows rendering.
//! That needs a display; the graphical loop is a thin shell over
//! this same client (poll, send held intent, render
//! `state.game`), and is compile-checked in CI.

use std::net::TcpListener;
use std::time::{Duration, Instant};

use undermere_client::NetClient;
use undermere_core::net::chunks_in_radius;
use undermere_core::{Tile, World, REACH};
use undermere_server::{reject, serve_ticks, NetInput, ServerConfig};

const SEED: u64 = 7;
const WIDTH: usize = 256;
const HEIGHT: usize = 128;

fn start_server(view_radius: i32, max_players: usize) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let config = ServerConfig {
        seed: SEED,
        width: WIDTH,
        height: HEIGHT,
        view_radius,
        // Faster than real time so digs finish quickly; the
        // simulated step stays 1/60s.
        tick_duration: Duration::from_millis(1),
        max_players,
    };
    std::thread::spawn(move || {
        let _ = serve_ticks(listener, config, Some(2_000_000));
    });
    port
}

/// Poll both clients until `done` holds or the deadline passes.
/// Returns every reject reason either client saw along the way.
fn poll_until(
    a: &mut NetClient,
    b: &mut NetClient,
    what: &str,
    mut done: impl FnMut(&NetClient, &NetClient) -> bool,
) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut rejects = Vec::new();
    while Instant::now() < deadline {
        let ea = a.poll();
        let eb = b.poll();
        assert!(ea.error.is_none(), "client A error: {:?}", ea.error);
        assert!(eb.error.is_none(), "client B error: {:?}", eb.error);
        rejects.extend(ea.rejects);
        rejects.extend(eb.rejects);
        if done(a, b) {
            return rejects;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("timed out waiting for {what}");
}

/// A diggable tile within reach of the player's centre, from the
/// client's own (authoritative) world, not inside the player body.
fn diggable_near_player(client: &NetClient) -> (i32, i32) {
    let world = &client.state.game.world;
    let (cx, cy) = client.state.game.player.center();
    let body = client.state.game.player;
    let mut best: Option<(i32, i32, f32)> = None;
    for ty in 0..HEIGHT as i32 {
        for tx in 0..WIDTH as i32 {
            let tile = world.get(tx, ty);
            if tile == Tile::Air || !tile.hardness().is_finite() {
                continue;
            }
            let overlaps_body = (tx as f32) < body.x + body.w
                && (tx as f32 + 1.0) > body.x
                && (ty as f32) < body.y + body.h
                && (ty as f32 + 1.0) > body.y;
            if overlaps_body {
                continue;
            }
            let dist = (tx as f32 + 0.5 - cx).hypot(ty as f32 + 0.5 - cy);
            if dist <= REACH - 1.0 && best.map(|(_, _, d)| dist < d).unwrap_or(true) {
                best = Some((tx, ty, dist));
            }
        }
    }
    let (tx, ty, _) = best.expect("no diggable tile near spawn");
    (tx, ty)
}

#[test]
fn two_clients_see_same_world_and_dig_propagates() {
    let port = start_server(3, 8);
    let addr = format!("127.0.0.1:{port}");
    let mut a = NetClient::connect(&addr, "ada").expect("client A connects");
    let mut b = NetClient::connect(&addr, "bea").expect("client B connects");
    assert_ne!(a.state.player_id, b.state.player_id);
    assert_eq!(a.state.view_radius, 3);

    // Baseline: one delta per subscribed chunk, then positions.
    let (cx, cy) = a.state.game.player.center();
    let expected_baseline =
        chunks_in_radius(cx.floor() as i32, cy.floor() as i32, 3, WIDTH, HEIGHT).len() as u64;
    poll_until(&mut a, &mut b, "baseline deltas", |a, b| {
        a.state.deltas_applied >= expected_baseline
            && b.state.deltas_applied >= expected_baseline
            && a.state.game.tick > 0
            && b.state.game.tick > 0
    });

    // Same world: both generated the baseline locally and applied
    // the same baseline deltas, so tiles and walls agree with
    // each other and with a fresh local generation.
    let fresh = World::generate(SEED, WIDTH, HEIGHT);
    assert_eq!(a.state.game.world.tiles, fresh.tiles);
    assert_eq!(b.state.game.world.tiles, fresh.tiles);
    assert_eq!(a.state.game.world.walls, b.state.game.world.walls);
    assert_eq!(a.state.game.world.seed, SEED);

    // An out-of-reach dig intent is refused with a reason code,
    // surfaced through poll events, and changes nothing.
    a.send_input(&NetInput {
        dig: Some((2, 2)),
        ..Default::default()
    });
    let rejects = poll_until(&mut a, &mut b, "out-of-reach reject", |a, _| {
        a.state.reject_count > 0
    });
    assert!(rejects.contains(&reject::OUT_OF_REACH), "{rejects:?}");
    assert_eq!(a.state.last_reject, Some(reject::OUT_OF_REACH));
    a.send_input(&NetInput::default());
    assert_eq!(b.state.game.world.tiles, fresh.tiles);

    // A holds a dig on a real tile; the cleared cell must appear
    // in B's world (and A's) via per-tick deltas.
    let (tx, ty) = diggable_near_player(&a);
    assert_ne!(b.state.game.world.get(tx, ty), Tile::Air);
    let b_deltas_before = b.state.deltas_applied;
    a.send_input(&NetInput {
        dig: Some((tx, ty)),
        ..Default::default()
    });
    poll_until(&mut a, &mut b, "dig to propagate to B", |a, b| {
        a.state.game.world.get(tx, ty) == Tile::Air && b.state.game.world.get(tx, ty) == Tile::Air
    });
    a.send_input(&NetInput::default());
    assert!(
        b.state.deltas_applied > b_deltas_before,
        "B applied the dig delta"
    );
    // Still the same world on both sides after the edit.
    poll_until(&mut a, &mut b, "post-dig settle", |a, b| {
        a.state.game.world.tiles == b.state.game.world.tiles
    });
    assert_eq!(a.state.game.world.walls, b.state.game.world.walls);

    // Held movement intent moves B's authoritative position; the
    // client never sends a position, the server steps the body.
    let start_x = b.state.game.player.x;
    b.send_input(&NetInput {
        right: true,
        ..Default::default()
    });
    poll_until(&mut a, &mut b, "B to move right", |_, b| {
        b.state.game.player.x > start_x + 2.0
    });
    b.send_input(&NetInput::default());
    assert_eq!(b.state.game.facing, 1.0);
}

#[test]
fn server_refusal_is_a_clean_connect_error() {
    // One seat: the second join gets the server's error frame
    // ("server is full") as a clean connect error, not a panic
    // or a half-open client.
    let port = start_server(1, 1);
    let addr = format!("127.0.0.1:{port}");
    let mut first = NetClient::connect(&addr, "first").expect("first client connects");
    let _ = first.poll();
    match NetClient::connect(&addr, "second") {
        Ok(_) => panic!("second client joined a full server"),
        Err(e) => assert!(
            e.to_string().contains("server is full"),
            "unexpected refusal: {e}"
        ),
    }
    // The seated client is unharmed by the refused join.
    let events = first.poll();
    assert!(events.error.is_none(), "{:?}", events.error);
}
