#include "../PDBacklightLevels.h"

#include <cassert>
#include <cstdio>

using namespace pdbacklight;

int main()
{
    LevelTable table;
    const uint32_t asusBcl[] = { 100, 0, 0, 10, 20, 50, 100 };
    assert(buildLevelTable(asusBcl, 7, &table));
    assert(table.min == 0);
    assert(table.max == 100);
    assert(table.count == 5);
    assert(table.levels[0] == 0);
    assert(table.levels[1] == 10);
    assert(table.levels[2] == 20);
    assert(table.levels[3] == 50);
    assert(table.levels[4] == 100);

    assert(percentFromRaw(table, 0) == 0);
    assert(percentFromRaw(table, 10) == 10);
    assert(percentFromRaw(table, 50) == 50);
    assert(percentFromRaw(table, 100) == 100);
    assert(percentFromRaw(table, 200) == 100);

    assert(rawFromPercent(table, 0) == 0);
    assert(rawFromPercent(table, 10) == 10);
    assert(rawFromPercent(table, 30) == 20);
    assert(rawFromPercent(table, 50) == 50);
    assert(rawFromPercent(table, 100) == 100);
    assert(rawFromPercent(table, 150) == 100);

    /* Unsorted levels and duplicates are normalized. */
    const uint32_t noisy[] = { 64, 0, 64, 32, 32, 99, 0, 8 };
    assert(buildLevelTable(noisy, 8, &table));
    assert(table.min == 0 && table.max == 99);
    assert(table.count == 5);
    assert(table.levels[0] == 0);
    assert(table.levels[1] == 8);
    assert(table.levels[2] == 32);
    assert(table.levels[3] == 64);
    assert(table.levels[4] == 99);

    /*
     * First two _BCL values are AC/battery levels, not min/max bounds.
     * A battery level may not be the minimum; endpoints come from all levels.
     */
    const uint32_t acBattery[] = { 100, 40, 10, 30, 60, 100 };
    assert(buildLevelTable(acBattery, 6, &table));
    assert(table.min == 10 && table.max == 100);
    assert(table.count == 5);
    assert(table.levels[0] == 10);
    assert(table.levels[1] == 30);
    assert(table.levels[2] == 40);
    assert(table.levels[3] == 60);
    assert(table.levels[4] == 100);

    /* Endpoints are added when firmware leaves them out of the usable list. */
    const uint32_t missingEnds[] = { 20, 2, 10, 15 };
    assert(buildLevelTable(missingEnds, 4, &table));
    assert(table.count == 4);
    assert(table.levels[0] == 2);
    assert(table.levels[1] == 10);
    assert(table.levels[2] == 15);
    assert(table.levels[3] == 20);

    /* Two-element _BCL still works and fixed-level panels are safe. */
    const uint32_t twoOnly[] = { 64, 0 };
    assert(buildLevelTable(twoOnly, 2, &table));
    assert(table.count == 2);
    assert(table.levels[0] == 0 && table.levels[1] == 64);

    const uint32_t fixed[] = { 10, 10 };
    assert(buildLevelTable(fixed, 2, &table));
    assert(table.count == 1 && table.levels[0] == 10);
    assert(rawFromPercent(table, 50) == 10);
    assert(percentFromRaw(table, 10) == 0);

    /* Invalid packages are rejected cleanly. */
    assert(!buildLevelTable(nullptr, 2, &table));
    assert(!buildLevelTable(asusBcl, 1, &table));
    assert(!buildLevelTable(asusBcl, 0, &table));

    /* Two differing AC/battery values both become usable levels. */
    const uint32_t twoDifferent[] = { 10, 20 };
    assert(buildLevelTable(twoDifferent, 2, &table));
    assert(table.min == 10 && table.max == 20);
    assert(table.count == 2);

    /* More than kMaxLevels elements are capped without overflowing. */
    uint32_t huge[kMaxLevels + 8];
    huge[0] = 200;
    huge[1] = 0;
    for (uint32_t i = 2; i < kMaxLevels + 8; i++) {
        huge[i] = i;
    }
    assert(buildLevelTable(huge, kMaxLevels + 8, &table));
    assert(table.count == kMaxLevels);
    assert(table.levels[0] == 0);
    assert(table.levels[table.count - 1] == 200);

    std::puts("PDBacklightLevels tests passed");
    return 0;
}
