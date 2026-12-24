import math
import unittest

from geo.distance import EARTH_RADIUS_KM, haversine_km


class HaversineTests(unittest.TestCase):
    def test_same_point_is_zero(self):
        self.assertEqual(haversine_km(51.5, -0.12, 51.5, -0.12), 0.0)

    def test_london_to_paris(self):
        self.assertAlmostEqual(haversine_km(51.5074, -0.1278, 48.8566, 2.3522), 343.56, places=2)

    def test_is_symmetric(self):
        there = haversine_km(40.7128, -74.0060, 34.0522, -118.2437)
        back = haversine_km(34.0522, -118.2437, 40.7128, -74.0060)
        self.assertAlmostEqual(there, back, places=9)

    def test_antipodes_are_half_a_circumference(self):
        self.assertAlmostEqual(haversine_km(0, 0, 0, 180), math.pi * EARTH_RADIUS_KM, places=6)


if __name__ == "__main__":
    unittest.main()
