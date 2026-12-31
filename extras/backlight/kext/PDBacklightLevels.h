#ifndef PDBACKLIGHT_LEVELS_H
#define PDBACKLIGHT_LEVELS_H

#include <stdint.h>

/*
 * Pure brightness-level logic shared by PDBacklight.kext and host tests.
 *
 * ACPI _BCL returns a package whose first two integers are the AC and battery
 * brightness levels (see ACPI spec and Linux acpi_video.c).  The remaining
 * integers are the supported levels.  Some firmware omits the first two
 * values from that list, so they are merged into the usable set here.  The
 * true minimum and maximum are the smallest and largest usable levels.
 * All user-space values are percentages in 0..100.
 */
namespace pdbacklight {

static const uint32_t kMaxLevels = 128;

struct LevelTable {
    uint32_t levels[kMaxLevels];
    uint32_t count;
    uint32_t min;
    uint32_t max;
};

inline void clearTable(LevelTable *table)
{
    if (!table) {
        return;
    }
    table->count = 0;
    table->min = 0;
    table->max = 0;
}

inline bool containsLevel(const LevelTable &table, uint32_t level)
{
    for (uint32_t i = 0; i < table.count; i++) {
        if (table.levels[i] == level) {
            return true;
        }
    }
    return false;
}

inline bool addLevel(LevelTable *table, uint32_t level)
{
    if (!table || table->count >= kMaxLevels ||
        containsLevel(*table, level)) {
        return true;
    }
    table->levels[table->count++] = level;
    return true;
}

inline void sortLevels(LevelTable *table)
{
    for (uint32_t i = 1; i < table->count; i++) {
        uint32_t value = table->levels[i];
        uint32_t j = i;
        while (j > 0 && table->levels[j - 1] > value) {
            table->levels[j] = table->levels[j - 1];
            j--;
        }
        table->levels[j] = value;
    }
}

/*
 * Build a normalized table from a raw _BCL integer package.  Returns false
 * when the package is too short or has no usable brightness levels.
 */
inline bool buildLevelTable(const uint32_t *values, uint32_t count,
                            LevelTable *table)
{
    if (!values || !table || count < 2) {
        return false;
    }
    clearTable(table);

    /* Keep two slots reserved for the AC/battery levels below. */
    for (uint32_t i = 2; i < count && table->count < kMaxLevels - 2; i++) {
        addLevel(table, values[i]);
    }

    /*
     * Some firmware omits the AC/battery levels from the supported list.
     * Merge them in as well; duplicates are ignored.
     */
    addLevel(table, values[0]);
    addLevel(table, values[1]);
    sortLevels(table);

    if (table->count == 0) {
        return false;
    }
    table->min = table->levels[0];
    table->max = table->levels[table->count - 1];
    return true;
}

inline uint32_t rawFromPercent(const LevelTable &table, uint32_t percent)
{
    if (table.count == 0) {
        return 0;
    }
    if (percent > 100) {
        percent = 100;
    }
    if (table.max <= table.min) {
        return table.min;
    }

    uint64_t span = (uint64_t)table.max - table.min;
    uint32_t target = table.min +
        (uint32_t)(((uint64_t)percent * span + 50) / 100);

    uint32_t best = table.levels[0];
    uint32_t bestDiff = (best > target) ? (best - target) : (target - best);
    for (uint32_t i = 1; i < table.count; i++) {
        uint32_t level = table.levels[i];
        uint32_t diff = (level > target) ? (level - target) : (target - level);
        if (diff < bestDiff) {
            best = level;
            bestDiff = diff;
        }
    }
    return best;
}

inline uint32_t percentFromRaw(const LevelTable &table, uint32_t raw)
{
    if (table.count == 0 || table.max <= table.min) {
        return 0;
    }
    if (raw <= table.min) {
        return 0;
    }
    if (raw >= table.max) {
        return 100;
    }
    uint64_t span = (uint64_t)table.max - table.min;
    uint64_t offset = (uint64_t)raw - table.min;
    return (uint32_t)((offset * 100 + span / 2) / span);
}

} /* namespace pdbacklight */

#endif /* PDBACKLIGHT_LEVELS_H */
