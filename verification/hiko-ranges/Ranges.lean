namespace Ranges

def minInt : Int := -(2^63)
def maxInt : Int := 2^63 - 1

structure Interval where
  lo : Int
  hi : Int
  valid : minInt ≤ lo ∧ lo ≤ hi ∧ hi ≤ maxInt

def top : Interval := ⟨minInt, maxInt, by decide⟩
def Fits (i : Interval) (x : Int) := i.lo ≤ x ∧ x ≤ i.hi
def Contains (outer inner : Interval) := outer.lo ≤ inner.lo ∧ inner.hi ≤ outer.hi

variable {a b c : Interval}

theorem contains_iff : Contains a b ↔ ∀ x, Fits b x → Fits a x := by
  constructor
  · intro h x hx
    exact ⟨Int.le_trans h.1 hx.1, Int.le_trans hx.2 h.2⟩
  · intro h
    have order := b.valid.2.1
    exact ⟨(h b.lo ⟨Int.le_refl _, order⟩).1, (h b.hi ⟨order, Int.le_refl _⟩).2⟩

theorem same_members : (∀ x, Fits a x ↔ Fits b x) ↔ a.lo = b.lo ∧ a.hi = b.hi := by
  constructor
  · intro h
    have ab : Contains a b := contains_iff.mpr fun x => (h x).mpr
    have ba : Contains b a := contains_iff.mpr fun x => (h x).mp
    exact ⟨Int.le_antisymm ab.1 ba.1, Int.le_antisymm ba.2 ab.2⟩
  · rintro ⟨hl, hh⟩ x
    simp only [Fits, hl, hh]

theorem contains_refl (a : Interval) : Contains a a := contains_iff.mpr fun _ h => h

theorem contains_trans (ab : Contains a b) (bc : Contains b c) : Contains a c :=
  contains_iff.mpr fun x hx => contains_iff.mp ab x (contains_iff.mp bc x hx)

theorem top_contains (a : Interval) : Contains top a := ⟨a.valid.1, a.valid.2.2⟩

abbrev Member (i : Interval) := {x : Int // Fits i x}

def widen (h : Contains a b) (x : Member b) : Member a :=
  ⟨x.val, contains_iff.mp h _ x.property⟩

theorem widen_value (h : Contains a b) (x : Member b) : (widen h x).val = x.val := rfl

abbrev Target := {i : Interval // i ≠ top}

def narrow (t : Target) (x : Member top) : Sum (Member t.val) (Member top) :=
  if low : x.val < t.val.lo then .inr x
  else if high : t.val.hi < x.val then .inr x
  else .inl ⟨x.val, Int.not_lt.mp low, Int.not_lt.mp high⟩

theorem narrow_success (t : Target) (x : Member top) :
    (narrow t x).isLeft = true ↔ Fits t.val x.val := by
  unfold narrow Fits
  repeat' split
  all_goals simp [Sum.isLeft] <;> omega

theorem narrow_value (t : Target) (x : Member top) :
    Sum.elim Subtype.val Subtype.val (narrow t x) = x.val := by
  unfold narrow
  repeat' split
  all_goals rfl

end Ranges
