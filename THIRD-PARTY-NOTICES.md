# Third-Party Notices

sidereon-c is licensed under the MIT License (see `LICENSE`). The linked
`sidereon`, `sidereon-core`, and `trust-region-least-squares` engine crates
contain, derive from, or include code, tables, and data from the third-party
sources listed below under their respective license and use terms (including
the IERS Conventions Software License and the NAIF Rules Regarding Use of
SPICE). Their required attributions, notices, and source-file copies ship with
this repository. No copyleft (GPL/LGPL/AGPL/MPL/EUPL/CDDL) code or dependencies
are included.

--------------------------------------------------------------------------------
## Orekit 13.1.10 and Hipparchus 4.0.3 (Apache License 2.0)

`sidereon-core` adapts Orekit 13.1.10 and Hipparchus 4.0.3 routines and
includes Orekit's IERS 2010 coefficient tables and fundamental nutation
arguments:

- IERS 2010 Earth orientation (`AbsoluteDate.java`, `DateComponents.java`,
  `TimeComponents.java`, `UTCScale.java`, `UTCTAIOffset.java`, `UT1Scale.java`,
  `CIRFProvider.java`, `TIRFProvider.java`, `ITRFProvider.java`,
  `Transform.java`, `EOPHistory.java`, `IERSConventions.java`,
  `FundamentalNutationArguments.java`, `NutationCodec.java`,
  `PoissonSeries.java`, `PoissonSeriesParser.java`, `PolynomialParser.java`,
  `PolynomialNutation.java`, `SeriesTerm.java`, `TideTerm.java`,
  `LuniSolarTerm.java`, `PlanetaryTerm.java`, `GeneralTerm.java`,
  `NoFarPlanetsTerm.java`, Copyright 2002-2025 CS GROUP; `TimeOffset.java`,
  Copyright 2022-2025 Luc Maisonobe; `KinematicTransform.java`, Copyright
  2022-2025 Romain Serra; Hipparchus `Rotation.java`, `Vector3D.java`,
  `HermiteInterpolator.java`, `FastMath.java`, and `MathArrays.java`, licensed
  to the Apache Software Foundation under contributor license agreements).
- JPL DE binary ephemeris reader (`JPLEphemeridesLoader.java`,
  `PosVelChebyshev.java`, `JPLCelestialBody.java`, `Frame.java`,
  `TimeScale.java`, `TDBScale.java`, `TCBScale.java`, Copyright 2002-2025
  CS GROUP; `JPLInertialTransformProvider.java`, Copyright 2002-2026 CS Group).
- Analytic zonal propagators: Eckstein-Hechler and Brouwer-Lyddane models and
  orbital element calculations from Orekit (Copyright 2002-2025 CS GROUP) with
  elementary functions and derivative arithmetic from Hipparchus.
- GNSS attitude module: Orekit `GNSSAttitudeContext`, turn providers, and
  `TurnSpan` (Copyright 2002-2025 CS GROUP), and Hipparchus
  `BracketingNthOrderBrentSolver`, `UnivariateSolverUtils`,
  `UnivariateDerivative2`, and `FieldVector3D`.
- Conjunction module: Orekit `DefaultEncounterLOF`,
  `ShortTermEncounter2DDefinition`, `StateCovariance`, and `Alfano2005`, and
  Hipparchus symmetric eigensolver, error function, and FastMath tables.

See [Apache License, Version 2.0](APACHE-2.0.txt),
[Orekit NOTICE](OREKIT-NOTICE.txt), and
[Hipparchus NOTICE](HIPPARCHUS-NOTICE.txt).

--------------------------------------------------------------------------------
## RTKLIB (BSD 2-Clause)

The integer least-squares (MLAMBDA/LAMBDA) solver (`lambda.c`), PPP measurement
update, broadcast ephemeris evaluators (`ephemeris.c`: `eph2pos`, `eph2clk`,
`geph2pos`, `geph2clk`, `seph2pos`, `deq`, `glorbit`) and selection routines
(`seleph`, `selgeph`, `selseph`, `satexclude`, `uniqnav`), and RTKLIB geometry,
precise ephemeris, single-frequency SPP, and HARDISP evaluations use or follow
RTKLIB. The full license text is in [RTKLIB-LICENSE.txt](RTKLIB-LICENSE.txt).

  Copyright (c) 2007-2020, T. Takasu, All rights reserved.

  Redistribution and use in source and binary forms, with or without
  modification, are permitted provided that the following conditions are met:

  1. Redistributions of source code must retain the above copyright notice,
     this list of conditions and the following disclaimer.
  2. Redistributions in binary form must reproduce the above copyright notice,
     this list of conditions and the following disclaimer in the documentation
     and/or other materials provided with the distribution.

  THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
  AND ANY EXPRESS OR IMPLIED WARRANTIES ARE DISCLAIMED. IN NO EVENT SHALL THE
  COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT,
  INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES ARISING IN ANY WAY
  OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH
  DAMAGE.

--------------------------------------------------------------------------------
## ERFA / SOFA (BSD 3-Clause)

Precession/nutation conventions, routines, and coefficient tables are derived
from ERFA (Essential Routines for Fundamental Astronomy), itself derived from
IAU SOFA. The full license text is in [ERFA-LICENSE.txt](ERFA-LICENSE.txt).

  Copyright (C) 2013-2023, NumFOCUS Foundation. All rights reserved.
  Licensed under the BSD 3-Clause License.

--------------------------------------------------------------------------------
## SciPy (BSD 3-Clause), Cephes, and Boost Math (Boost Software License 1.0)

`trust-region-least-squares` ports SciPy trust-region iteration, robust loss,
finite-difference, bounded-variable least squares (`bvls.py`, `lsq_linear.py`),
and Lawson-Hanson non-negative least squares (`nnls.c`) routines.
`sidereon-core` includes Cephes inverse-gamma and normal functions (Cephes Math
Library, Copyright 1984-1995 Stephen L. Moshier) and Brent's root solver
(credited to Charles Harris), covered by
[SCIPY-LICENSE.txt](SCIPY-LICENSE.txt). The inverse-gamma seed and Lanczos
coefficients include Boost Math material (Copyright John Maddock 2006) under
the [Boost Software License, Version 1.0](BOOST-LICENSE.txt).

  Copyright (c) 2001-2002 Enthought, Inc. 2003, SciPy Developers.
  All rights reserved.
  Licensed under the BSD 3-Clause License.

--------------------------------------------------------------------------------
## IERS Conventions Software (IERS Conventions Software License)

The solid-earth, ocean, pole, and zonal Earth tide implementations in
`sidereon-core` derive from the IERS Conventions reference routines
(`DEHANTTIDEINEL.F`, official source accessed 2026-07-20:
https://iers-conventions.obspm.fr/content/chapter7/software/dehanttideinel/DEHANTTIDEINEL.F;
`ARG2.F`; `HARDISP.F`, via RTKLIB `tides.c`; `DEHANTTIDEINEL.F`, via RTKLIB
demo5 `tides.c`; Chapter 8 `RG_ZONT2.F` rev. 2011-12-20; and `FUNDARG.F` rev.
2010-02-25). These routines are governed by the IERS Conventions Software
License (not an OSI permissive license; its terms restrict unmodified
redistribution and require renamed routines, derived-work descriptions, and
preservation of the IERS acknowledgment and disclaimer).

The intact license notice is reproduced in
[IERS-CONVENTIONS-SOFTWARE-LICENSE.txt](IERS-CONVENTIONS-SOFTWARE-LICENSE.txt).
The five derived engine source files retaining the IERS acknowledgments,
renamed routines, and derived-work descriptions are shipped under
`third_party_source/`:

- `third_party_source/tides/mod.rs`
- `third_party_source/tides/ocean.rs`
- `third_party_source/tides/ocean_rtklib.rs`
- `third_party_source/igs_erp/zonal_tides.rs`
- `third_party_source/rtk_filter/relpos_tide.rs`

This Sidereon derived work is neither distributed by nor endorsed by the IERS
Conventions Center.

--------------------------------------------------------------------------------
## Reference BLAS and LAPACK 3.12.1 (Modified BSD 3-Clause)

`trust-region-least-squares` ports Reference BLAS and LAPACK 3.12.1 thin-SVD
(`DGESDD`) and BLAS routines, and `sidereon-core` (`astro/math/netlib.rs`,
`lstsq.rs`, `small_matrix.rs`) ports unblocked Householder QR
(`DGEQR2`, `DLARFG`, `DLARF1F`), small-system least squares (`DGELSD` /
`DLALSD`), and small-matrix linear solve, inverse, and 2x2 symmetric
eigensolver routines (`DGESV`, `DGETRF2`, `DGETRS`, `DLASWP`, `DTRSM`,
`DLAEV2`). The full license text is in
[NETLIB-LICENSE.txt](NETLIB-LICENSE.txt).

  Copyright (c) 1992-2025 The University of Tennessee and The University
                          of Tennessee Research Foundation.  All rights
                          reserved.
  Copyright (c) 2000-2025 The University of California Berkeley. All
                          rights reserved.
  Copyright (c) 2006-2025 The University of Colorado Denver.  All rights
                          reserved.
  Licensed under the Modified BSD 3-Clause License.

--------------------------------------------------------------------------------
## GeographicLib 2.2 (MIT)

`sidereon-core` (`geodesic.rs`, `geodesic/polygon.rs`) ports the ellipsoid
geodesic series, starting guesses, inverse solver, and `PolygonArea` of
GeographicLib 2.2's `geodesic.c`. The full license text is in
[GEOGRAPHICLIB-LICENSE.txt](GEOGRAPHICLIB-LICENSE.txt).

  Copyright (c) 2012-2025, Charles Karney.
  Licensed under the MIT License.

--------------------------------------------------------------------------------
## NAIF CSPICE N0067 (NASA/JPL SPICE Rules)

`sidereon-core` (`astro/spk.rs`, `astro/spk/`, and `astro/body_frames/`)
follows the algorithms, arithmetic order, and constants of NAIF CSPICE N0067
(SPK/DAF segment lookup and evaluators, NAIF inertial frames, IAU WGCCRE 2015 /
`pck00011.tpc` orientation models, binary PCK types 2, 3, and 20, lunar PA/ME
frames, ellipsoid and surface geometry, and SPICELIB rotation/vector helpers).

SPICE is implemented and maintained by the California Institute of Technology /
Jet Propulsion Laboratory (JPL) under contract to NASA and sponsored by NASA's
Planetary Science Division. Per the NAIF Rules Regarding Use of SPICE
(`https://naif.jpl.nasa.gov/naif/rules.html`, JPL Clearance CL#05-2438): SPICE
components are publicly available without fee or licensing for non-commercial
and commercial use (TSPA export designation); redistribution of the unmodified
SPICE Toolkit requires prior written clearance from the NAIF manager, while
derived third-party SPICE-based software is permitted without NAIF support;
modifications must be noted; and acknowledgement of NASA's SPICE system is
encouraged. This Sidereon implementation is not supported or endorsed by NAIF,
JPL, Caltech, or NASA.

  THIS SOFTWARE AND ANY RELATED MATERIALS WERE CREATED BY THE CALIFORNIA
  INSTITUTE OF TECHNOLOGY (CALTECH) UNDER A U.S. GOVERNMENT CONTRACT WITH THE
  NATIONAL AERONAUTICS AND SPACE ADMINISTRATION (NASA). THE SOFTWARE IS
  TECHNOLOGY AND SOFTWARE PUBLICLY AVAILABLE UNDER U.S. EXPORT LAWS AND IS
  PROVIDED "AS-IS" TO THE RECIPIENT WITHOUT WARRANTY OF ANY KIND, INCLUDING ANY
  WARRANTIES OF PERFORMANCE OR MERCHANTABILITY OR FITNESS FOR A PARTICULAR USE
  OR PURPOSE (AS SET FORTH IN UNITED STATES UCC§2312-§2313) OR FOR ANY PURPOSE
  WHATSOEVER, FOR THE SOFTWARE AND RELATED MATERIALS, HOWEVER USED.

  IN NO EVENT SHALL CALTECH, ITS JET PROPULSION LABORATORY, OR NASA BE LIABLE
  FOR ANY DAMAGES AND/OR COSTS, INCLUDING, BUT NOT LIMITED TO, INCIDENTAL OR
  CONSEQUENTIAL DAMAGES OF ANY KIND, INCLUDING ECONOMIC DAMAGE OR INJURY TO
  PROPERTY AND LOST PROFITS, REGARDLESS OF WHETHER CALTECH, JPL, OR NASA BE
  ADVISED, HAVE REASON TO KNOW, OR, IN FACT, SHALL KNOW OF THE POSSIBILITY.

  RECIPIENT BEARS ALL RISK RELATING TO QUALITY AND PERFORMANCE OF THE SOFTWARE
  AND ANY RELATED MATERIALS, AND AGREES TO INDEMNIFY CALTECH AND NASA FOR ALL
  THIRD-PARTY CLAIMS RESULTING FROM THE ACTIONS OF RECIPIENT IN THE USE OF THE
  SOFTWARE

--------------------------------------------------------------------------------
## f2c / libf2c (AT&T / Lucent Technologies / Bellcore Permission Notice)

`sidereon-core` (`astro/body_frames/spice_math.rs`: `d_mod`, `pow_di`;
`astro/spk/propagation.rs`: `d_mod`) ports the corresponding `f2c` / `libf2c`
Fortran runtime helpers used by CSPICE.

  Copyright 1990 - 1997 by AT&T, Lucent Technologies and Bellcore.

  Permission to use, copy, modify, and distribute this software
  and its documentation for any purpose and without fee is hereby
  granted, provided that the above copyright notice appear in all
  copies and that both that the copyright notice and this
  permission notice and warranty disclaimer appear in supporting
  documentation, and that the names of AT&T, Bell Laboratories,
  Lucent or Bellcore or any of their entities not be used in
  advertising or publicity pertaining to distribution of the
  software without specific, written prior permission.

  AT&T, Lucent and Bellcore disclaim all warranties with regard to
  this software, including all implied warranties of
  merchantability and fitness.  In no event shall AT&T, Lucent or
  Bellcore be liable for any special, indirect or consequential
  damages or any damages whatsoever resulting from loss of use,
  data or profits, whether in an action of contract, negligence or
  other tortious action, arising out of or in connection with the
  use or performance of this software.

--------------------------------------------------------------------------------
## python-sgp4 (MIT) and Vallado / CelesTrak SGP4

`sidereon-core` (`astro/sgp4/` and `astro/tle.rs`) ports David Vallado's SGP4
C++ reference implementation distributed through CelesTrak and wrapped by
`python-sgp4` (`https://github.com/brandon-rhodes/python-sgp4`).

Reference citation requested by `python-sgp4` and CelesTrak:

  Vallado, David A., Paul Crawford, Richard Hujsak, and T.S. Kelso,
  "Revisiting Spacetrack Report #3," presented at the AIAA/AAS
  Astrodynamics Specialist Conference, Keystone, CO, 2006 August 21–24,
  AIAA 2006-6753 (`https://celestrak.org/publications/AIAA/2006-6753/`,
  `https://celestrak.org/software/vallado-sw.php`).

  The MIT License (MIT)
  Copyright © 2012–2016 Brandon Rhodes

  Permission is hereby granted, free of charge, to any person obtaining a copy
  of this software and associated documentation files (the "Software"), to deal
  in the Software without restriction, including without limitation the rights
  to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
  copies of the Software, and to permit persons to whom the Software is
  furnished to do so, subject to the following conditions:

  The above copyright notice and this permission notice shall be included in
  all copies or substantial portions of the Software.

  THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
  IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
  FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
  AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
  LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
  OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
  SOFTWARE.

--------------------------------------------------------------------------------
## FDLIBM (Sun Microsystems Permission Notice)

`sidereon-core` (`astro/math/fdlibm.rs`) ports the FDLIBM sine, cosine, and
binary64 Payne-Hanek argument-reduction routines (`e_rem_pio2`, `k_rem_pio2`,
`k_sin`, `k_cos`).

  Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.

  Developed at SunSoft, a Sun Microsystems, Inc. business.
  Permission to use, copy, modify, and distribute this
  software is freely granted, provided that this notice
  is preserved.

--------------------------------------------------------------------------------
## Reference specifications and embedded data (no source code copied)

The following informed implementations from public specifications/literature or
supply embedded reference tables and test data; no source code was copied:

- Frame/time-scale conventions cross-checked against Skyfield (MIT) and the IAU
  conventions.
- Galileo NeQuick-G: implemented from European Commission, "European GNSS
  (Galileo) Open Service: Ionospheric Correction Algorithm for Galileo Single
  Frequency Users", Issue 1.2, September 2016
  (https://www.gsc-europa.eu/sites/default/files/sites/all/files/Galileo_Ionospheric_Model.pdf).
  The embedded MODIP (`modipNeQG_wrapped.txt`) and monthly CCIR
  (`ccir11.txt`-`ccir22.txt`) tables in `sidereon-core`
  (`src/ionex/nequick_g_data.rs`) were converted from the document's Annex C
  text files to Rust arrays. Source acknowledgement per European GNSS Service
  Centre Terms of Use
  (https://www.gsc-europa.eu/terms-of-use#copyright, authorising downloading,
  reproduction and use of all materials and documents published on the Website
  with source acknowledgement): © EU 2011-2026. Document copyright
  © European Commission, 2016, subject to the document's Terms of Use and
  Disclaimers (p. i).
- NRLMSISE-00: U.S. Naval Research Laboratory (public domain).
- EGM96 geoid undulation grid (`egm96_geoid_1deg.bin` in `sidereon-core`):
  Earth Gravitational Model 1996, a joint NIMA (now NGA) / NASA GSFC / Ohio
  State University model. As a work of the U.S. Government it is in the public
  domain and is distributed by NGA without restriction. The embedded file is the
  official 15-arcminute grid (`WW15MGH.DAC`) decimated to a 1-degree lattice.
- Regional geoid test windows under `bindings/c/tests/fixtures/geoid/`:
  - `geoid18_prvi_window_le.bin` and `geoid18_prvi_window.gtx`: small windows
    cut from NOAA National Geodetic Survey GEOID18 (`g2018p0`), works of the
    U.S. Government in the public domain (17 U.S.C. 105).
  - `nrcan_ht2_nodata_window.gtx`: small window cut from Natural Resources
    Canada `HT2_2010v70.gtx` (via OSGeo `proj-datumgrid`), distributed under
    the Open Government Licence - Canada.
  - `qgeoidcol2023_deg_window.isg`: small window cut from Q. Liu, M. Schmidt,
    L. Sánchez, L. Moisés, and D. Cortez (2023), `QGeoidCOL2023`, GFZ Data
    Services / ISG (`doi:10.5880/isg.2023.007`), licensed under CC BY 4.0.
- `bindings/c/tests/fixtures/sp3/igs21114.sp3`: the final orbit combination of the
  International GNSS Service (IGS) for 2020-06-25, from
  `http://garner.ucsd.edu/pub/products/2111/igs21114.sp3.Z`, decompressed and
  otherwise unchanged (SHA-256
  `9aee9d7db35a381f1c39435d7b707bd5cefe61d552bdd146ed915b09ba6f7b29`). The products
  of the IGS are open under its terms of use, with attribution.
- `bindings/c/tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3`: numerically
  integrated orbits for 2020-06-25, no product of an analysis center. The GPS orbits and
  clocks are fitted to the final combination of the IGS (`igs21114.sp3`, `igs21115.sp3`
  and `igs21114.clk`), those of the other systems to the broadcast file
  `BRDC00WRD_R_20201770000_01D_MN.rnx`, with the Earth rotation of `igs21117.erp`, all
  from `https://igs.bkg.bund.de/root_ftp/IGS`.
