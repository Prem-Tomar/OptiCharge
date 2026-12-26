import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import control as c


class BatteryTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        base = Path(folder.name)
        paths = patch.multiple(c, POWER=base / "power", DMI=base / "dmi",
                               BOOT=base / "id", STATE=base / "limit")
        paths.start()
        self.addCleanup(paths.stop)
        c.DMI.mkdir()
        (c.DMI / "sys_vendor").write_text("ASUSTeK COMPUTER INC.")
        (c.DMI / "product_name").write_text("ZenBook Pro Duo UX581GV_UX581GV")
        c.BOOT.write_text("first-boot")
        self.bat = c.POWER / "BAT0"
        self.bat.mkdir(parents=True)
        for field, value in {"type": "Battery", "capacity": "94", "status": "Discharging",
                             "energy_full": "46995000", "energy_full_design": "71008000",
                             c.ATTRIBUTE: "100"}.items():
            (self.bat / field).write_text(value)
        self.path = self.bat / c.ATTRIBUTE
        ac = c.POWER / "AC0"
        ac.mkdir()
        (ac / "type").write_text("Mains")
        self.online = ac / "online"
        self.online.write_text("1")

    def test_status(self):
        self.assertEqual(c.inspect()["health"], "66%")
        self.assertEqual(c.inspect()["level"], "94")
        self.assertEqual(c.inspect()["problem"], "")
        self.assertFalse(c.STATE.exists())

    def test_persistence(self):
        for limit in ("40", "65", "80", "100", "60"):
            c.apply(limit)
            self.assertEqual(c.saved()["base"], limit)
            self.path.write_text("100")
            c.apply("restore")
            self.assertEqual(c.read(self.path), limit)
        self.assertEqual(c.inspect()["level"], "94")

    def test_manual(self):
        c.apply("60")
        (self.bat / "capacity").write_text("51")
        c.apply("once80")
        c.apply("restore")
        self.assertEqual(c.read(self.path), "80")
        self.online.write_text("0")
        c.apply("reconcile")
        self.assertEqual(c.read(self.path), "60")
        c.apply("once100")
        self.online.write_text("1")
        c.apply("reconcile")
        self.assertEqual(c.read(self.path), "100")
        c.BOOT.write_text("new-boot")
        c.apply("restore")
        self.assertEqual(c.read(self.path), "60")

    def test_clear(self):
        c.apply("80")
        c.apply("off")
        self.assertFalse(c.STATE.exists())
        self.path.write_text("80")
        c.apply("restore")
        self.assertEqual(c.read(self.path), "80")

    def test_calendar_and_skips(self):
        for day in range(15, 26):
            with patch.object(c.random, "randint", return_value=day):
                start = 1798288000
                s = c.new_plan(start, "60")
                due, full = start + day*c.DAY, start + 45*c.DAY
                self.assertEqual((s["due"], s["full"]), (due, full))
                def tick(plan, now, ac=True, level=58):
                    return c.decide(plan, "reconcile", now, "boot", ac, level, "Charging")
                self.assertEqual(tick(s, due-1)[1], "60")
                self.assertEqual(tick(s, due+1, False)[1], "60")
                late, val = tick(s, due+2*c.DAY)
                self.assertEqual(val, "80")
                self.assertEqual(late["full"], full)
                done, val = tick(late, due+2*c.DAY+5, level=80)
                self.assertEqual(val, "60")
                next_pair, val = tick(done, full)
                self.assertEqual(val, "100")
                self.assertEqual(next_pair["due"], full + day*c.DAY)
                self.assertEqual(tick(next_pair, full+1, level=100)[1], "60")
                self.assertEqual(tick(next_pair, full+12*3600)[1], "60")
                self.assertEqual(tick(s, full+2*c.DAY)[1], "100")
                self.assertEqual(tick(s, full+2*c.DAY, False)[1], "60")
                for level in (0, 49, 50, 55, 60, 70, 71, 97, 100):
                    checked, val = tick(s, full, True, level)
                    ok = 50 <= level <= 70
                    self.assertEqual(val, "100" if ok else "60")
                    self.assertEqual(checked["full"], full+45*c.DAY)
                    if not ok:
                        self.assertEqual(tick(checked, full+600, True, 60)[1], "60")
                        self.assertIn("skipped", checked["result"])
                        self.assertEqual(tick(checked, full+45*c.DAY, True, 60)[1], "100")
                self.assertEqual(tick(s, full+1, level=100)[1], "60")
                self.assertGreater(tick(s, full+370*c.DAY)[0]["due"],full+370*c.DAY)

    def test_full_now_outside_range(self):
        c.apply("60")
        c.apply("once100")
        self.assertEqual(c.read(self.path), "100")
        (self.bat / "capacity").write_text("100")
        c.apply("reconcile")
        self.assertEqual(c.read(self.path), "60")

    def test_pause_and_resume(self):
        c.apply("60")
        c.apply("pause")
        s = c.saved()
        self.assertFalse(s["auto"])
        self.assertEqual(c.decide(s,"reconcile",s["full"],"boot",True,56,"Charging")[1],"60")
        c.apply("auto")
        self.assertTrue(c.saved()["auto"])
        self.assertEqual(c.saved()["full"],s["full"])

    def test_no_redundant_writes(self):
        c.apply("60")
        with patch.object(c,"write_limit") as writer:
            c.apply("reconcile")
            writer.assert_not_called()
            self.path.write_text("100")
            c.apply("reconcile")
            writer.assert_called_once_with(self.path,"60")

    def test_no_threshold(self):
        self.path.unlink()
        with self.assertRaises(ValueError):
            c.apply("60")
        self.assertFalse(self.path.exists())

    def test_no_asus(self):
        (c.DMI / "sys_vendor").write_text("Other")
        with self.assertRaises(ValueError):
            c.apply("60")
        self.assertEqual(c.read(self.path), "100")

    def test_ambiguous(self):
        other = c.POWER / "BAT1"
        other.mkdir()
        (other / "type").write_text("Battery")
        with self.assertRaises(ValueError):
            c.apply("60")
        self.assertEqual(c.read(self.path), "100")
        (other / "scope").write_text("Device")
        self.assertFalse(c.inspect()["problem"])

    def test_bad_command(self):
        for action in ("trip", "39", "-1", "101", "0", "../../../", "80\n60"):
            with self.assertRaises(ValueError):
                c.apply(action)
        self.assertEqual(c.read(self.path), "100")

    def test_corrupt_preference(self):
        c.STATE.write_text("30")
        c.apply("restore")
        self.assertEqual(c.read(self.path), "100")

    def test_write_refused(self):
        c.apply("60")
        with patch.object(c.os, "open", side_effect=PermissionError):
            with self.assertRaises(PermissionError):
                c.apply("80")
        self.assertEqual(c.saved()["base"], "60")

    def test_readback_mismatch(self):
        c.apply("60")
        with patch.object(c.os, "write", return_value=3):
            with self.assertRaises(ValueError):
                c.apply("80")
        self.assertEqual(c.saved()["base"], "60")


if __name__ == "__main__":
    unittest.main()
