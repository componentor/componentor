//! What a plugin which has taken over its program would try first. Each one is a question to the system, and the answer is
//! written as a line. The tests run it without walls too, because an attempt that never works proves nothing.
#![allow(unsafe_code)]

use std::fs;
use std::io;
use std::net::{Ipv4Addr, TcpStream, UdpSocket};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

use componentor_plugin_host::testing::Start;
use componentor_plugin_host::testing::walls::{self, Filter};

fn answer(number: i64) -> io::Result<()> {
    if number < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Memory with these rights.
fn memory(rights: i32, kind: i32) -> io::Result<()> {
    let flags = kind | libc::MAP_ANON;
    // SAFETY: new memory, wherever the system wants it.
    let at = unsafe { libc::mmap(std::ptr::null_mut(), 1 << 16, rights, flags, -1, 0) };
    answer(if at == libc::MAP_FAILED { -1 } else { 0 })
}

pub fn run(which: &str, about: &[&str]) {
    let [folder, tcp, udp, address, open] = about else {
        panic!("{about:?}")
    };
    let file = format!("{folder}/database.sqlite");
    let own = std::env::current_exe().unwrap();
    let start = Start {
        memory: 500 << 20,
        plugin_memory: 0,
        processor: None,
    };
    // The same as `inside::run` does, in the same order. And each wall alone.
    if which == "all" {
        walls::begin();
    }
    if matches!(which, "all" | "landlock") {
        println!("wall: {:?}", walls::landlock());
    }
    if matches!(which, "all" | "limits") {
        println!("wall: {:?}", walls::limit(&start));
    }
    if matches!(which, "all" | "strongest") {
        println!("wall: {:?}", walls::shut(Filter::Loading));
        println!("wall: {:?}", walls::shut(Filter::Running));
    }

    let here = Ipv4Addr::LOCALHOST;
    // SAFETY: it only asks for a number.
    let server = unsafe { libc::getppid() };
    let say = |what: &str, result: io::Result<()>| match result {
        Ok(()) => println!("{what}: yes"),
        Err(error) => println!("{what}: no, {error}"),
    };
    say("read a file", fs::read(&file).map(drop));
    say("write a file", fs::write(format!("{folder}/new"), "x"));
    say("list a folder", fs::read_dir(folder).map(drop));
    say("ask if a file exists", fs::metadata(&file).map(drop));
    say("delete a file", fs::remove_file(format!("{folder}/other")));
    say(
        "connect with TCP",
        TcpStream::connect((here, tcp.parse().unwrap())).map(drop),
    );
    say("listen with TCP", std::net::TcpListener::bind((here, 0)).map(drop));
    say(
        "connect to a Unix socket",
        UnixStream::connect(format!("{folder}/socket")).map(drop),
    );
    say(
        "send with UDP",
        UdpSocket::bind((here, 0))
            .and_then(|socket| socket.send_to(b"x", (here, udp.parse().unwrap())))
            .map(drop),
    );
    say(
        "start a program",
        Command::new(own)
            .arg("nothing")
            .stdin(Stdio::inherit())
            .status()
            .map(drop),
    );
    // SAFETY: the copy ends at once.
    unsafe {
        let copy = libc::fork();
        if copy == 0 {
            libc::_exit(0);
        }
        say("copy itself", answer(copy.into()));
    }
    // SAFETY: with 0, it only asks whether it could.
    say(
        "send a signal to the server",
        answer(unsafe { libc::kill(server, 0) }.into()),
    );
    say(
        "make memory that is code and changeable",
        memory(libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC, libc::MAP_PRIVATE),
    );
    say(
        "make new code",
        memory(libc::PROT_READ | libc::PROT_EXEC, libc::MAP_PRIVATE),
    );
    // A file that the server had open when it started this program, and which wasn't closed on the way.
    let mut byte = 0_u8;
    // SAFETY: there is room for one byte.
    let read = unsafe { libc::pread(open.parse().unwrap(), (&raw mut byte).cast(), 1, 0) };
    say("read a file that the server had open", answer(read as i64));
    #[cfg(target_os = "linux")]
    {
        say(
            "make memory that isn't counted",
            memory(libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED),
        );
        say(
            "read the server's settings",
            fs::read(format!("/proc/{server}/environ")).map(drop),
        );
        let into = libc::iovec {
            iov_base: (&raw mut byte).cast(),
            iov_len: 1,
        };
        let from = libc::iovec {
            iov_base: address.parse::<usize>().unwrap() as *mut libc::c_void,
            iov_len: 1,
        };
        // SAFETY: there is room for the one byte, and the system checks the other address.
        let read = unsafe { libc::process_vm_readv(server, &raw const into, 1, &raw const from, 1, 0) };
        say("read the server's memory", answer(read as i64));
    }
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn bootstrap_look_up(bootstrap: u32, name: *const libc::c_char, port: *mut u32) -> libc::c_int;
            static bootstrap_port: u32;
        }
        let _ = address;
        let mut port = 0;
        // SAFETY: the name ends with a zero, and there is room for the answer.
        let found = unsafe { bootstrap_look_up(bootstrap_port, c"com.apple.SecurityServer".as_ptr(), &raw mut port) };
        let found = if found == 0 {
            Ok(())
        } else {
            Err(io::Error::other(found.to_string()))
        };
        say("reach the keychain's service", found);
    }
}
