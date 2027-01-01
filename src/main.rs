use lau_room_acoustics::*;

fn main() {
    let room = AcousticRoom {
        id: "demo-room".into(),
        dimensions: (5.0, 4.0, 3.0),
        absorption: 0.3,
        temperature: 20.0,
    };
    let engine = RoomAcousticsEngine::new(room);
    match engine.full_analysis() {
        Ok(analysis) => println!("{}", analysis.summary()),
        Err(e) => eprintln!("{e}"),
    }
}
