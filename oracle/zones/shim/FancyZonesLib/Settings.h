#pragma once
enum struct OverlappingZonesAlgorithm : int { Smallest = 0, Largest = 1, Positional = 2, ClosestCenter = 3 };
struct Settings { OverlappingZonesAlgorithm overlappingZonesAlgorithm; };
struct FancyZonesSettings { static inline Settings value{}; static const Settings& settings() { return value; } };
