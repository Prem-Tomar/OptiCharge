import plistlib
import unittest
from unittest.mock import patch, call
import opticharge as oc


class MacAdapterTests(unittest.TestCase):
    def test_apple_readings(self):
        data = dict(MaxCapacity=100, CurrentCapacity=61, AppleRawMaxCapacity=4100,
                    DesignCapacity=5000, ExternalConnected=True, IsCharging=True)
        self.assertEqual(oc.parse_battery(plistlib.dumps([data])), (61, True, "Charging", "82.0%"))
        with self.assertRaises(ValueError):
            oc.parse_battery(plistlib.dumps([]))

    def test_preview_and_override(self):
        with patch.object(oc, "set_limit") as write, patch.object(oc, "save"):
            def step(plan, action, level, boot="boot"):
                return oc.update(action, plan, (level, True, "Idle", ""), 1800000000, boot)
            step({}, "reconcile", 92)
            write.assert_not_called()
            p = step({}, "60", 92)
            p = step(p, "once100", 92)
            p = step(p, "reconcile", 94)
            step(p, "reconcile", 100)
            self.assertEqual(write.call_args_list, [call("60"), call("100"), call("60")])

    def test_batt_failure(self):
        with patch.object(oc, "set_limit", side_effect=RuntimeError), patch.object(oc, "save") as save:
            with self.assertRaises(RuntimeError):
                oc.update("60", {}, (51, True, "Idle", ""), 1800000000, "boot")
            save.assert_not_called()


if __name__ == "__main__":
    unittest.main()
