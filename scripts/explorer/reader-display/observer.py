"""Patch the established display observer in a private guest payload only."""


def observer(text):
    def change(old, new):
        nonlocal text
        assert text.count(old) == 1, old
        text = text.replace(old, new)

    assert text.count("y + 8") == 3
    text = text.replace("y + 8", "y + 24")
    change("y + 16 < height", "y + 32 < height")
    change("    var posted: Int64?", """    var posted: Int64?
    var before: UInt64 = 0
    var media: UInt64 = 0
    var post: UInt64 = 0
    var after: UInt64 = 0

    func calibration() -> String {
        let lo = mach_absolute_time()
        let ca = UInt64((CACurrentMediaTime() * 1e9).rounded())
        let hi = mach_absolute_time()
        return "\\(lo) \\(ca) \\(hi)"
    }""")
    change("        posted = Int64(CACurrentMediaTime() * 1e6)", """        before = mach_absolute_time()
        media = UInt64((CACurrentMediaTime() * 1e9).rounded())
        posted = Int64(media / 1000)
        post = mach_absolute_time()""")
    change("        #if PICK\n        emit", "        after = mach_absolute_time()\n        #if PICK\n        emit")
    change('emit("ready")', r'emit("ready \(timebase.numer) \(timebase.denom) \(calibration())")')
    change(r'emit("marker \(us) \(x) \(y + 24)")',
           r'emit("marker \(tick) \(x) \(y + 24) \(calibration())")')
    change("if let point, let posted {", "if let point, posted != nil {")
    change(r'emit("click \(posted) \(us)")',
           r'emit("click \(before) \(media) \(post) \(after) \(tick) \(green ? 2 : 1) \(calibration())")')
    return text
