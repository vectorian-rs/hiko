---- MODULE IntegerRanges ----
EXTENDS Integers, TLC
CONSTANT CheckUpper
VARIABLES target, lo, hi, x, accepted

\* Index 1 is the full domain. The third column is the independent oracle.
Intervals == <<
  <<-2, 2, {-2,-1,0,1,2}>>,
  <<-2,-2, {-2}>>, <<-2,-1, {-2,-1}>>, <<-2,0, {-2,-1,0}>>, <<-2,1, {-2,-1,0,1}>>,
  <<-1,-1, {-1}>>, <<-1,0, {-1,0}>>, <<-1,1, {-1,0,1}>>, <<-1,2, {-1,0,1,2}>>,
  <<0,0, {0}>>, <<0,1, {0,1}>>, <<0,2, {0,1,2}>>,
  <<1,1, {1}>>, <<1,2, {1,2}>>, <<2,2, {2}>>
>>
Members(i) == Intervals[i][3]
CanWiden(i, j) == Intervals[j][1] <= Intervals[i][1] /\ Intervals[i][2] <= Intervals[j][2]
Widen(v) == v
Narrow(l, h, v) == l <= v /\ (~CheckUpper \/ v <= h)

Init ==
  /\ target \in 2..15
  /\ x \in -2..2
  /\ lo = Intervals[target][1]
  /\ hi = Intervals[target][2]
  /\ accepted = Narrow(lo, hi, x)

Next == FALSE

\* Require every endpoint pair exactly once, including top.
ContainmentMatchesInclusion ==
  /\ \A l, h \in -2..2 : l <= h =>
       \E i \in 1..15 : Intervals[i][1] = l /\ Intervals[i][2] = h
  /\ \A i, j \in 1..15 : CanWiden(i,j) = (Members(i) \subseteq Members(j))

WideningPreservesMembers ==
  \A i, j \in 1..15 : CanWiden(i,j) =>
    \A v \in Members(i) : Widen(v) = v /\ Widen(v) \in Members(j)

NarrowingMatchesMembership == accepted = (x \in Members(target))
====
