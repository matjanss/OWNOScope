//! `println!` and the like for the whole program: the standard ones panic when the
//! reader has gone, as in `ownoscope --autoset | head -1`. These drop the text and let
//! the job finish, so that the scope is let go of in the usual way.
//! Tests keep the standard ones, which the test harness can capture.

#[cfg(not(test))]
macro_rules! println {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}

#[cfg(not(test))]
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}
