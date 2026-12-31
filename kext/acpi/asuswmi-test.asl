/*
 * Minimal ASUS WMI test device for QEMU/PureDarwin.
 *
 * Exposes a PNP0C14 device with _UID "ATK" and the WMNB/IANE methods used by
 * AsusWMI.kext. Only the whitelisted DevIDs from AsusWMIIds.h are emulated.
 * Values are intentionally simple and deterministic for smoke tests.
 */
DefinitionBlock ("", "SSDT", 2, "ASUS", "WMITEST", 1)
{
    Scope (\_SB)
    {
        Device (ATKD)
        {
            Name (_HID, "PNP0C14")
            Name (_UID, "ATK")
            Name (BATL, 80)
            Name (PROF, 0)
            Name (BLVL, 80)
            Name (KBL, 2)
            Name (MUXM, 0)
            Name (DGDS, 1)

            Method (WMNB, 3, Serialized)
            {
                Local0 = Zero
                Local0 = DerefOf (Index (Arg2, 0))
                Local0 |= (DerefOf (Index (Arg2, 1)) << 8)
                Local0 |= (DerefOf (Index (Arg2, 2)) << 16)
                Local0 |= (DerefOf (Index (Arg2, 3)) << 24)

                Local1 = Zero
                Local1 = DerefOf (Index (Arg2, 4))
                Local1 |= (DerefOf (Index (Arg2, 5)) << 8)
                Local1 |= (DerefOf (Index (Arg2, 6)) << 16)
                Local1 |= (DerefOf (Index (Arg2, 7)) << 24)

                /* INIT */
                If (LEqual (Arg1, 0x54494E49))
                {
                    Return (Zero)
                }

                /* DSTS or older DCTS */
                If (LEqual (Arg1, 0x53545344) || LEqual (Arg1, 0x53544344))
                {
                    /* Battery charge limit: 0x00120057 */
                    If (LEqual (Local0, 0x00120057))
                    {
                        Return (Or (0x00010000, BATL))
                    }
                    /* Platform profile: 0x00120075, fallback 0x00110019 */
                    If (LEqual (Local0, 0x00120075) || LEqual (Local0, 0x00110019))
                    {
                        Return (Or (0x00010000, PROF))
                    }
                    /* Thermal control: tenths of Kelvin (3001 = 27 C) */
                    If (LEqual (Local0, 0x00110011))
                    {
                        Return (Or (0x00010000, 3001))
                    }
                    /* Fan speed in units of 100 RPM (25 = 2500 RPM). */
                    If (LEqual (Local0, 0x00110013))
                    {
                        Return (Or (0x00010000, 25))
                    }
                    If (LEqual (Local0, 0x00110014))
                    {
                        Return (Or (0x00010000, 26))
                    }
                    If (LEqual (Local0, 0x00090016) || LEqual (Local0, 0x00090026))
                    {
                        Return (Or (0x00010000, MUXM))
                    }
                    If (LEqual (Local0, 0x00090020) || LEqual (Local0, 0x00090120))
                    {
                        Return (Or (0x00010000, DGDS))
                    }
                    If (LEqual (Local0, 0x00050011) || LEqual (Local0, 0x00050012))
                    {
                        Return (Or (0x00010000, BLVL))
                    }
                    If (LEqual (Local0, 0x00050021))
                    {
                        Return (Or (0x00010000, KBL))
                    }
                    If (LEqual (Local0, 0x00090018))
                    {
                        Return (0x00010000)
                    }
                    Return (0xFFFFFFFE)
                }

                /* DEVS */
                If (LEqual (Arg1, 0x53564544))
                {
                    If (LEqual (Local0, 0x00120057))
                    {
                        If (LAnd (LGreaterEqual (Local1, 40), LLessEqual (Local1, 100)))
                        {
                            BATL = Local1
                            Return (One)
                        }
                        Return (0xFFFFFFFE)
                    }
                    If (LEqual (Local0, 0x00120075) || LEqual (Local0, 0x00110019))
                    {
                        If (LLessEqual (Local1, 2))
                        {
                            PROF = Local1
                            Return (One)
                        }
                        Return (0xFFFFFFFE)
                    }
                    If (LEqual (Local0, 0x00050021))
                    {
                        /* Linux writes 0x80 | level to enable the backlight. */
                        If (LLessEqual (And (Local1, 0x7F), 3))
                        {
                            KBL = And (Local1, 0x7F)
                            Return (One)
                        }
                        Return (0xFFFFFFFE)
                    }
                    If (LEqual (Local0, 0x00090016) || LEqual (Local0, 0x00090026))
                    {
                        If (LLessEqual (Local1, 1))
                        {
                            MUXM = Local1
                            Return (One)
                        }
                        Return (0xFFFFFFFE)
                    }
                    If (LEqual (Local0, 0x00090020))
                    {
                        If (LLessEqual (Local1, 1))
                        {
                            DGDS = Local1
                            Return (One)
                        }
                        Return (0xFFFFFFFE)
                    }
                    Return (0xFFFFFFFE)
                }

                Return (0xFFFFFFFE)
            }

            Method (IANE, 0, NotSerialized)
            {
                Return (0xAE)
            }
        }
    }
}
