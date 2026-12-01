% Kundur two-area system, load flow of Example 12.6.
% Source: P. Kundur, Power System Stability and Control, McGraw-Hill 1994, Example 12.6 (Fig. E12.8). Data as tabulated on
% Colib, "Kundur two-area system" (M. Franke, Fraunhofer IEE, CC-BY-4.0), https://colib.net/testCases/kundur_two_area_system/
% (tables 2, 6, 7, 8 and the line lengths of figure 1; downloaded 2026-11-29).
% 100 MVA base, 230 kV network, 20 kV generator buses. Line per km: r 0.0001, x 0.001, b 0.00175 pu. Step-up transformers 900 MVA,
% x 0.15 pu on their rating = 0.15*100/900 pu here, ratio 230/20 (off-nominal 1). Loads constant power, shunt capacitors constant
% impedance (Gs/Bs). G1 is the slack at its printed angle 20.2 deg; G2..G4 hold 700, 719, 700 MW. No Q limits (none printed).
function mpc = kundur_two_area
mpc.version = '2';
mpc.baseMVA = 100;
%	bus_i	type	Pd	Qd	Gs	Bs	area	Vm	Va	baseKV	zone	Vmax	Vmin
mpc.bus = [
	1	3	0	0	0	0	1	1.03	20.2	20	1	1.1	0.9;
	2	2	0	0	0	0	1	1.01	10.5	20	1	1.1	0.9;
	3	2	0	0	0	0	2	1.03	-6.8	20	1	1.1	0.9;
	4	2	0	0	0	0	2	1.01	-17	20	1	1.1	0.9;
	5	1	0	0	0	0	1	1	0	230	1	1.1	0.9;
	6	1	0	0	0	0	1	1	0	230	1	1.1	0.9;
	7	1	967	100	0	200	1	1	0	230	1	1.1	0.9;
	8	1	0	0	0	0	1	1	0	230	1	1.1	0.9;
	9	1	1767	100	0	350	2	1	0	230	1	1.1	0.9;
	10	1	0	0	0	0	2	1	0	230	1	1.1	0.9;
	11	1	0	0	0	0	2	1	0	230	1	1.1	0.9;
];
%	bus	Pg	Qg	Qmax	Qmin	Vg	mBase	status	Pmax	Pmin
mpc.gen = [
	1	700	0	9999	-9999	1.03	100	1	2000	0;
	2	700	0	9999	-9999	1.01	100	1	2000	0;
	3	719	0	9999	-9999	1.03	100	1	2000	0;
	4	700	0	9999	-9999	1.01	100	1	2000	0;
];
%	fbus	tbus	r	x	b	rateA	rateB	rateC	ratio	angle	status	angmin	angmax
mpc.branch = [
	1	5	0	0.0166666666666667	0	0	0	0	0	0	1	-360	360;
	2	6	0	0.0166666666666667	0	0	0	0	0	0	1	-360	360;
	3	11	0	0.0166666666666667	0	0	0	0	0	0	1	-360	360;
	4	10	0	0.0166666666666667	0	0	0	0	0	0	1	-360	360;
	5	6	0.0025	0.025	0.04375	0	0	0	0	0	1	-360	360;
	6	7	0.001	0.01	0.0175	0	0	0	0	0	1	-360	360;
	7	8	0.011	0.11	0.1925	0	0	0	0	0	1	-360	360;
	7	8	0.011	0.11	0.1925	0	0	0	0	0	1	-360	360;
	8	9	0.011	0.11	0.1925	0	0	0	0	0	1	-360	360;
	8	9	0.011	0.11	0.1925	0	0	0	0	0	1	-360	360;
	9	10	0.001	0.01	0.0175	0	0	0	0	0	1	-360	360;
	10	11	0.0025	0.025	0.04375	0	0	0	0	0	1	-360	360;
];
