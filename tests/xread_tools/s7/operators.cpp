void v01(int o, int p, int q, int r, int *ptr, int x, int y) { (o != p ? x : y) = 1; }
void v02(int o, int p, int q, int r, int *ptr, int x, int y) { (o % p ? x : y) = 1; }
void v03(int o, int p, int q, int r, int *ptr, int x, int y) { (o & p ? x : y) = 1; }
void v04(int o, int p, int q, int r, int *ptr, int x, int y) { (o && p ? x : y) = 1; }
void v05(int o, int p, int q, int r, int *ptr, int x, int y) { (o * p ? x : y) = 1; }
void v06(int o, int p, int q, int r, int *ptr, int x, int y) { (o + p ? x : y) = 1; }
void v07(int o, int p, int q, int r, int *ptr, int x, int y) { (o - p ? x : y) = 1; }
void v08(int o, int p, int q, int r, int *ptr, int x, int y) { (o / p ? x : y) = 1; }
void v09(int o, int p, int q, int r, int *ptr, int x, int y) { (o < p ? x : y) = 1; }
void v10(int o, int p, int q, int r, int *ptr, int x, int y) { (o << p ? x : y) = 1; }
void v11(int o, int p, int q, int r, int *ptr, int x, int y) { (o <= p ? x : y) = 1; }
void v12(int o, int p, int q, int r, int *ptr, int x, int y) { (o == p ? x : y) = 1; }
void v13(int o, int p, int q, int r, int *ptr, int x, int y) { (o > p ? x : y) = 1; }
void v14(int o, int p, int q, int r, int *ptr, int x, int y) { (o >= p ? x : y) = 1; }
void v15(int o, int p, int q, int r, int *ptr, int x, int y) { (o >> p ? x : y) = 1; }
void v16(int o, int p, int q, int r, int *ptr, int x, int y) { (o ^ p ? x : y) = 1; }
void v17(int o, int p, int q, int r, int *ptr, int x, int y) { (o and p ? x : y) = 1; }
void v18(int o, int p, int q, int r, int *ptr, int x, int y) { (o bitand p ? x : y) = 1; }
void v19(int o, int p, int q, int r, int *ptr, int x, int y) { (o bitor p ? x : y) = 1; }
void v20(int o, int p, int q, int r, int *ptr, int x, int y) { (o not_eq p ? x : y) = 1; }
void v21(int o, int p, int q, int r, int *ptr, int x, int y) { (o or p ? x : y) = 1; }
void v22(int o, int p, int q, int r, int *ptr, int x, int y) { (o xor p ? x : y) = 1; }
void v23(int o, int p, int q, int r, int *ptr, int x, int y) { (o | p ? x : y) = 1; }
void v24(int o, int p, int q, int r, int *ptr, int x, int y) { (o || p ? x : y) = 1; }
void v25(int o, int p, int q, int r, int *ptr, int x, int y) { (! o ? x : y) = 1; }
void v26(int o, int p, int q, int r, int *ptr, int x, int y) { (+ o ? x : y) = 1; }
void v27(int o, int p, int q, int r, int *ptr, int x, int y) { (- o ? x : y) = 1; }
void v28(int o, int p, int q, int r, int *ptr, int x, int y) { (compl o ? x : y) = 1; }
void v29(int o, int p, int q, int r, int *ptr, int x, int y) { (not o ? x : y) = 1; }
void v30(int o, int p, int q, int r, int *ptr, int x, int y) { (~ o ? x : y) = 1; }
void v31(int o, int p, int q, int r, int *ptr, int x, int y) { ((o %= p) ? x : y) = 1; }
void v32(int o, int p, int q, int r, int *ptr, int x, int y) { ((o &= p) ? x : y) = 1; }
void v33(int o, int p, int q, int r, int *ptr, int x, int y) { ((o *= p) ? x : y) = 1; }
void v34(int o, int p, int q, int r, int *ptr, int x, int y) { ((o += p) ? x : y) = 1; }
void v35(int o, int p, int q, int r, int *ptr, int x, int y) { ((o -= p) ? x : y) = 1; }
void v36(int o, int p, int q, int r, int *ptr, int x, int y) { ((o /= p) ? x : y) = 1; }
void v37(int o, int p, int q, int r, int *ptr, int x, int y) { ((o <<= p) ? x : y) = 1; }
void v38(int o, int p, int q, int r, int *ptr, int x, int y) { ((o = p) ? x : y) = 1; }
void v39(int o, int p, int q, int r, int *ptr, int x, int y) { ((o >>= p) ? x : y) = 1; }
void v40(int o, int p, int q, int r, int *ptr, int x, int y) { ((o ^= p) ? x : y) = 1; }
void v41(int o, int p, int q, int r, int *ptr, int x, int y) { ((o and_eq p) ? x : y) = 1; }
void v42(int o, int p, int q, int r, int *ptr, int x, int y) { ((o or_eq p) ? x : y) = 1; }
void v43(int o, int p, int q, int r, int *ptr, int x, int y) { ((o xor_eq p) ? x : y) = 1; }
void v44(int o, int p, int q, int r, int *ptr, int x, int y) { ((o |= p) ? x : y) = 1; }
void v45(int o, int p, int q, int r, int *ptr, int x, int y) { (o++ && p ? x : y) = 1; }
void v46(int o, int p, int q, int r, int *ptr, int x, int y) { (++o && p ? x : y) = 1; }
void v47(int o, int p, int q, int r, int *ptr, int x, int y) { ((o + 1) > 0 ? x : y) = 1; }
void v48(int o, int p, int q, int r, int *ptr, int x, int y) { (o == 'a' ? x : y) = 1; }
void v49(int o, int p, int q, int r, int *ptr, int x, int y) { (o && true ? x : y) = 1; }
void v50(int o, int p, int q, int r, int *ptr, int x, int y) { (o || false ? x : y) = 1; }
void v51(int o, int p, int q, int r, int *ptr, int x, int y) { (ptr != nullptr ? x : y) = 1; }
void v52(int o, int p, int q, int r, int *ptr, int x, int y) { (true ? x : y) = 1; }
void v53(int o, int p, int q, int r, int *ptr, int x, int y) { ((o += (p = q)) && r ? x : y) = 1; }
void v54(int o, int p, int q, int r, int *ptr, int x, int y) { ((+o - -p) == ~q ? x : y) = 1; }
void v55(int o, int p, int q, int r, int *ptr, int x, int y) { (ptr + o ? x : y) = 1; }
void v56(int o, int p, int q, int r, int *ptr, int x, int y) { (o++ ? x : y) = 1; }
void v57(int o, int p, int q, int r, int *ptr, int x, int y) { (++o ? x : y) = 1; }
void v58(int o, int p, int q, int r, int *ptr, int x, int y) { (o > 0.25 ? x : y) = 1; }
void v59(int o, int p, int q, int r, int *ptr, int x, int y) { (o < 1'000u ? x : y) = 1; }
void v60(int o, int x, int y) { (o > 25e-2 ? x : y) = 1; }
