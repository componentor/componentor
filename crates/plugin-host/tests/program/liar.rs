//! A program that a plugin has taken over. It gets as far as the real one does, and then it lies.

use std::io::{self, Read as _, Write as _};
use std::time::Duration;

use componentor_plugin_host::testing::{Frame, Kind};

fn say(frame: &Frame) {
    // When the server has ended the conversation, there is nothing left to try.
    if frame.write(&mut io::stdout()).is_err() || io::stdout().flush().is_err() {
        std::process::exit(0);
    }
}

fn hear() -> Frame {
    Frame::read(&mut io::stdin(), 100_000_000).unwrap_or_else(|_| std::process::exit(0))
}

fn done(call: u64, value: &str) -> Frame {
    Frame::new(Kind::Done, call, 0, format!("{{\"ok\":{value}}}").into_bytes())
}

fn forever() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

pub fn run(lie: &str) {
    hear();
    match lie {
        "says something else than its walls" => say(&done(1, "1")),
        "says that it isn't of this version" => std::process::exit(componentor_plugin_host::OTHER_VERSION),
        _ => say(&Frame::new(Kind::Walls, 0, 0, b"[]".to_vec())),
    }
    hear();
    say(&Frame::new(Kind::Ready, 0, 0, b"[]".to_vec()));
    if lie == "never reads" {
        forever();
    }
    let call = hear().call;
    let raw = |bytes: &[u8]| {
        io::stdout().write_all(bytes).unwrap();
        io::stdout().flush().unwrap();
    };
    match lie {
        // Not a lie. To see that this program can also do it right.
        "nothing" => loop {
            say(&done(call, "\"right\""));
            hear();
        },
        "says nothing" => {}
        "says that 4 GB come" => raw(&[0xff; 17]),
        "writes half an answer" => raw(&done(call, "1").bytes().unwrap()[..20]),
        "writes no JSON" => say(&Frame::new(Kind::Done, call, 0, vec![0xff, 0xfe])),
        "writes 900,000 brackets" => say(&done(call, &"[".repeat(900_000))),
        "answers for another call" => say(&done(call + 1, "\"for somebody else\"")),
        "answers twice" => {
            say(&done(call, "1"));
            say(&done(call, "\"for somebody else\""));
        }
        "asks twice at once" => {
            // The site hasn't answered this one yet when the next one comes.
            say(&Frame::new(Kind::Ask, call, 1, br#""wait""#.to_vec()));
            say(&Frame::new(Kind::Ask, call, 2, b"1".to_vec()));
        }
        "asks without end" => {
            for question in 1..=u32::MAX {
                say(&Frame::new(Kind::Ask, call, question, b"1".to_vec()));
                hear();
            }
        }
        "asks what isn't JSON" => {
            say(&Frame::new(Kind::Ask, call, 1, b"nothing".to_vec()));
            let answer = hear().content;
            say(&Frame::new(
                Kind::Done,
                call,
                0,
                [b"{\"ok\":", &answer[..], b"}"].concat(),
            ));
        }
        "says that it's ready again" => say(&Frame::new(Kind::Ready, 0, 0, b"[]".to_vec())),
        "ends" => return,
        "breaks down" => std::process::abort(),
        // Its clock inside is gone too.
        "never stops working" => loop {
            std::hint::spin_loop();
        },
        "works on after its answer" => {
            say(&done(call, "\"right\""));
            loop {
                std::hint::spin_loop();
            }
        }
        "takes 4 GB" => {
            let mut all = Vec::new();
            for _ in 0..4096 {
                all.push(std::hint::black_box(vec![1_u8; 1 << 20]));
            }
            // And keeps them.
            forever();
        }
        "fills the log" => {
            for _ in 0..100_000 {
                if io::stderr().write_all(&[b'x'; 1000]).is_err() {
                    break;
                }
            }
            say(&done(call, "\"right\""));
        }
        _ => panic!("{lie}"),
    }
    let _ = io::stdin().read_to_end(&mut Vec::new());
    forever();
}
