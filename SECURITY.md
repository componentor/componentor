# Security

If you find a security hole in Componentor, please tell us before you tell anybody else, so that people can be protected before it's known.

**Don't open an issue for it.** Issues can be read by everyone. Use one of these instead:

- **On GitHub:** open the **Security** tab of this repository and choose **Report a vulnerability**. Only you and we can read it.
- **By email:** [post@siglar.no](mailto:post@siglar.no). Write "Security" first in the subject.

It helps if you tell us:

- which version you use, and how it's installed
- what somebody could do with the hole
- the steps to see it, on a site with nothing important in it

Please try it only on a site of your own. Don't look at other people's data, and don't disturb a service that others use.

## What happens then

A person reads your report and answers you. When the hole is confirmed, we fix it, release a new version, and tell people what to do. If you want, we name you as the one who found it. We have no paid rewards.

## Which versions get fixes

Only the newest test version. Until 1.0, please upgrade to it before you report something, and check whether it's still there.

## Holes in what we build on

Componentor contains a copy of [Laravel for Rust](https://github.com/laravel/rust-framework), in `vendor/laravel-rust`. If the hole is there, tell us anyway. We pass it on to them, and may fix our copy first.
