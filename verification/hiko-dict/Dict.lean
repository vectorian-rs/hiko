import Std

/- Persistent AVL model of crates/hiko-dict/src/lib.rs. Keys are ranks in a
   strict total order. The key of a replacement need not be a new handle. -/
namespace Dict
variable {V : Type}
abbrev Entry (V : Type) := Nat × V
inductive Tree (V : Type) where
  | nil
  | node (l : Tree V) (p : Entry V) (r : Tree V) (height size : Nat)
open Tree

def ht : Tree V → Nat
  | nil => 0
  | node _ _ _ h _ => h

def count : Tree V → Nat
  | nil => 0
  | node _ _ _ _ n => n

def entries : Tree V → List (Entry V)
  | nil => []
  | node l p r _ _ => entries l ++ p :: entries r

def Good : Tree V → Prop
  | nil => True
  | node l _ r h n => Good l ∧ Good r ∧ h = max (ht l) (ht r) + 1 ∧
      n = count l + count r + 1 ∧ ht l ≤ ht r + 1 ∧ ht r ≤ ht l + 1

def make (l : Tree V) (p : Entry V) (r : Tree V) :=
  node l p r (max (ht l) (ht r) + 1) (count l + count r + 1)

def balance (l : Tree V) (p : Entry V) (r : Tree V) : Tree V :=
  if ht r + 1 < ht l then
    match l with
    | node a x b _ _ =>
      if ht a < ht b then
        match b with
        | node c y d _ _ => make (make a x c) y (make d p r)
        | nil => nil
      else make a x (make b p r)
    | nil => nil
  else if ht l + 1 < ht r then
    match r with
    | node a x b _ _ =>
      if ht b < ht a then
        match a with
        | node c y d _ _ => make (make l p c) y (make d x b)
        | nil => nil
      else make (make l p a) x b
    | nil => nil
  else make l p r

set_option maxHeartbeats 2000000 in
theorem balanced {l r : Tree V} (p : Entry V) (hl : Good l) (hr : Good r)
    (leftBound : ht l ≤ ht r + 2) (rightBound : ht r ≤ ht l + 2) :
    let t := balance l p r
    Good t ∧ entries t = entries (make l p r) ∧
    max (ht l) (ht r) ≤ ht t ∧ ht t ≤ max (ht l) (ht r) + 1 ∧
    (ht l ≤ ht r + 1 → ht r ≤ ht l + 1 → ht t = max (ht l) (ht r) + 1) := by
  dsimp only
  unfold balance
  split
  · cases l with
    | nil => simp [ht] at *
    | node a x b _ _ =>
      dsimp only
      split
      · cases b <;> simp [Good, ht, make, entries, List.append_assoc] at * <;>
          (repeat' first | apply And.intro | omega | grind only)
      · simp [Good, ht, make, entries, List.append_assoc] at *
        (repeat' first | apply And.intro | omega | grind only)
  · split
    · cases r with
      | nil => simp [ht] at *
      | node a x b _ _ =>
        dsimp only
        split
        · cases a <;> simp [Good, ht, make, entries, List.append_assoc] at * <;>
            (repeat' first | apply And.intro | omega | grind only)
        · simp [Good, ht, make, entries, List.append_assoc] at *
          (repeat' first | apply And.intro | omega | grind only)
    · simp [Good, ht, make, entries, hl, hr] at *
      omega

def insert (k : Nat) (v : V) : Tree V → Tree V
  | nil => make nil (k,v) nil
  | node l p r h n =>
    if k < p.1 then balance (insert k v l) p r
    else if p.1 < k then balance l p (insert k v r)
    else node l (p.1,v) r h n

def pop : Tree V → Option (Entry V × Tree V)
  | nil => none
  | node l p r _ _ => match pop l with
    | none => some (p,r)
    | some (q,t) => some (q,balance t p r)

def remove (k : Nat) : Tree V → Tree V
  | nil => nil
  | node l p r _ _ =>
    if k < p.1 then balance (remove k l) p r
    else if p.1 < k then balance l p (remove k r)
    else if ht l = 0 then r
    else match pop r with
    | none => l
    | some (q,t) => balance l q t

theorem grows (k : Nat) (v : V) {t : Tree V} (ok : Good t) :
    Good (insert k v t) ∧ ht t ≤ ht (insert k v t) ∧ ht (insert k v t) ≤ ht t + 1 := by
  induction t with
  | nil => simp [insert, make, Good, ht]
  | node l p r h n il ir =>
    rw [Good] at ok
    rw [insert, show ht (node l p r h n) = h from rfl]
    split
    · have a := il ok.1
      have z := balanced p a.1 ok.2.1 (by omega) (by omega)
      exact ⟨z.1, by omega⟩
    split
    · have a := ir ok.2.1
      have z := balanced p ok.1 a.1 (by omega) (by omega)
      exact ⟨z.1, by omega⟩
    exact ⟨ok, Nat.le_refl _, Nat.le_succ _⟩

theorem pop_ok {t : Tree V} (ok : Good t) :
    match pop t with
    | none => t = nil
    | some (q,s) => Good s ∧ entries t = q :: entries s ∧ ht s ≤ ht t ∧ ht t ≤ ht s + 1 := by
  induction t with
  | nil => rfl
  | node l p r h n il _ =>
    rw [Good] at ok
    have ih := il ok.1
    rw [pop, entries, show ht (node l p r h n) = h from rfl]
    cases e : pop l with
    | none =>
      rw [e] at ih
      change l = nil at ih
      subst l
      rw [show ht (nil : Tree V) = 0 from rfl] at ok
      dsimp only
      exact ⟨ok.2.1, rfl, by omega, by omega⟩
    | some pair =>
      obtain ⟨q,s⟩ := pair
      rw [e] at ih
      dsimp only at ih ⊢
      have z := balanced p ih.1 ok.2.1 (by omega) (by omega)
      exact ⟨z.1, by rw [ih.2.1, z.2.1]; rfl, by omega, by omega⟩

theorem shrinks (k : Nat) {t : Tree V} (ok : Good t) :
    Good (remove k t) ∧ ht (remove k t) ≤ ht t ∧ ht t ≤ ht (remove k t) + 1 := by
  induction t with
  | nil => simp [remove, Good]
  | node l p r h n il ir =>
    rw [Good] at ok
    rw [remove, show ht (node l p r h n) = h from rfl]
    split
    · have a := il ok.1
      have z := balanced p a.1 ok.2.1 (by omega) (by omega)
      exact ⟨z.1, by omega⟩
    split
    · have a := ir ok.2.1
      have z := balanced p ok.1 a.1 (by omega) (by omega)
      exact ⟨z.1, by omega⟩
    split
    · exact ⟨ok.2.1, by omega, by omega⟩
    have ih := pop_ok ok.2.1
    cases e : pop r with
    | none =>
      rw [e] at ih
      change r = nil at ih
      subst r
      rw [show ht (nil : Tree V) = 0 from rfl] at ok
      dsimp only
      exact ⟨ok.1, by omega, by omega⟩
    | some pair =>
      obtain ⟨q,s⟩ := pair
      rw [e] at ih
      dsimp only at ih ⊢
      have z := balanced q ok.1 ih.1 (by omega) (by omega)
      exact ⟨z.1, by omega⟩

def Ordered (xs : List (Entry V)) := xs.Pairwise (fun a b => a.1 < b.1)

theorem ordered_node {xs ys : List (Entry V)} {p : Entry V} :
    Ordered (xs ++ p :: ys) ↔ Ordered xs ∧ Ordered ys ∧
      (∀ a ∈ xs, a.1 < p.1) ∧ (∀ b ∈ ys, p.1 < b.1) := by
  simp only [Ordered, List.pairwise_append, List.pairwise_cons, List.mem_cons]
  grind

def put (k : Nat) (v : V) : List (Entry V) → List (Entry V)
  | [] => [(k,v)]
  | p :: xs => if k < p.1 then (k,v) :: p :: xs else if p.1 < k then p :: put k v xs
    else (k,v) :: xs

theorem put_mem (k : Nat) (v : V) {xs : List (Entry V)} (ok : Ordered xs) (a : Entry V) :
    a ∈ put k v xs ↔ a = (k,v) ∨ (a ∈ xs ∧ a.1 ≠ k) := by
  induction xs with
  | nil => simp [put]
  | cons p xs ih =>
    rw [Ordered, List.pairwise_cons] at ok
    have h := ih ok.2
    rw [put]
    split <;> try split
    all_goals simp only [List.mem_cons, h]; grind

theorem put_order (k : Nat) (v : V) {xs : List (Entry V)} (ok : Ordered xs) :
    Ordered (put k v xs) := by
  induction xs with
  | nil => simp [put, Ordered]
  | cons p xs ih =>
    rw [Ordered, List.pairwise_cons] at ok
    have h := ih ok.2
    have m := put_mem k v (xs := xs) ok.2
    rw [put]
    split <;> try split
    all_goals simp only [Ordered, List.pairwise_cons, List.mem_cons] at *; grind

theorem put_prefix (k : Nat) (v : V) (xs ys : List (Entry V))
    (lt : ∀ a ∈ xs, a.1 < k) : put k v (xs ++ ys) = xs ++ put k v ys := by
  induction xs with
  | nil => rfl
  | cons p xs ih =>
    simp only [List.cons_append, put, ite_eq_right (Nat.not_lt_of_ge (Nat.le_of_lt (lt p (by simp)))),
      ite_eq_left (lt p (by simp)), ih (fun a ha => lt a (by simp [ha]))]

theorem put_before (k : Nat) (v : V) (xs ys : List (Entry V)) (p : Entry V) (lt : k < p.1) :
    put k v (xs ++ p :: ys) = put k v xs ++ p :: ys := by
  induction xs with
  | nil => simp [put, lt]
  | cons a xs ih =>
    simp only [List.cons_append, put]
    split <;> simp [ih]
    split <;> rfl

theorem insert_spec (k : Nat) (v : V) {t : Tree V} (ok : Good t) (ord : Ordered (entries t)) :
    entries (insert k v t) = put k v (entries t) := by
  induction t with
  | nil => rfl
  | node l p r h n il ir =>
    rw [Good] at ok
    rw [entries, ordered_node] at ord
    rw [insert, entries]
    split
    · rename_i lt
      have a := grows k v ok.1
      rw [(balanced p a.1 ok.2.1 (by omega) (by omega)).2.1, put_before k v _ _ p lt]
      simp only [make, entries, il ok.1 ord.1]
    rename_i ge
    rw [put_prefix k v _ _ (fun x hx => Nat.lt_of_lt_of_le (ord.2.2.1 x hx) (by omega)), put,
      ite_eq_right ge]
    split
    · have a := grows k v ok.2.1
      rw [(balanced p ok.1 a.1 (by omega) (by omega)).2.1]
      simp only [make, entries, ir ok.2.1 ord.2.1]
    rw [entries, show k = p.1 by omega]

def erase (k : Nat) (xs : List (Entry V)) := xs.filter (fun a => a.1 != k)

theorem erase_miss (k : Nat) {xs : List (Entry V)} (absent : ∀ a ∈ xs, a.1 ≠ k) :
    erase k xs = xs := by
  apply List.filter_eq_self.mpr
  simpa using absent

theorem remove_spec (k : Nat) {t : Tree V} (ok : Good t) (ord : Ordered (entries t)) :
    entries (remove k t) = erase k (entries t) := by
  induction t with
  | nil => rfl
  | node l p r h n il ir =>
    rw [Good] at ok
    rw [entries, ordered_node] at ord
    rw [remove, entries, erase, List.filter_append, List.filter_cons]
    change _ = erase k (entries l) ++ (if (p.1 != k) then p :: erase k (entries r) else erase k (entries r))
    split
    · have a := shrinks k ok.1
      rw [(balanced p a.1 ok.2.1 (by omega) (by omega)).2.1,
        erase_miss k (xs := entries r) (by grind), ite_eq_left (by simp; omega)]
      simp only [make, entries, il ok.1 ord.1]
    rw [erase_miss k (xs := entries l) (by grind)]
    split
    · have a := shrinks k ok.2.1
      rw [(balanced p ok.1 a.1 (by omega) (by omega)).2.1, ite_eq_left (by simp; omega)]
      simp only [make, entries, ir ok.2.1 ord.2.1]
    have eq : p.1 = k := by omega
    rw [erase_miss k (xs := entries r) (by grind), ite_eq_right (show ¬(p.1 != k) = true by simp [eq])]
    split
    · cases l with
      | nil => rfl
      | node => simp [Good, ht] at *; omega
    have ih := pop_ok ok.2.1
    cases e : pop r with
    | none =>
      rw [e] at ih
      change r = nil at ih
      subst r
      simp [entries]
    | some pair =>
      obtain ⟨q,s⟩ := pair
      rw [e] at ih
      dsimp only at ih ⊢
      rw [(balanced q ok.1 ih.1 (by omega) (by omega)).2.1, ih.2.1]
      rfl

-- Count one three-way comparison per visited node on the actual lookup path.
def search (k : Nat) : Tree V → Option V × Nat
  | nil => (none, 0)
  | node l p r _ _ =>
    let next := if k < p.1 then search k l else if p.1 < k then search k r else (some p.2, 0)
    (next.1, next.2 + 1)

def get (k : Nat) (t : Tree V) := (search k t).1
def comparisons (k : Nat) (t : Tree V) := (search k t).2

theorem lookup (k : Nat) (v : V) {t : Tree V} (ord : Ordered (entries t)) :
    get k t = some v ↔ (k,v) ∈ entries t := by
  induction t with
  | nil => simp [get, search, entries]
  | node l p r h n il ir =>
    rw [entries, ordered_node] at ord
    have a := il ord.1
    have b := ir ord.2.1
    simp only [get, search, entries, List.mem_append, List.mem_cons] at a b ⊢
    split <;> try split
    all_goals grind

theorem distinct_size {t : Tree V} (ok : Good t) (ord : Ordered (entries t)) :
    count t = (entries t).length ∧ ((entries t).map Prod.fst).Nodup := by
  refine ⟨?_, ?_⟩
  · clear ord
    induction t with
    | nil => rfl
    | node l p r h n il ir =>
      rw [Good] at ok
      change n = (entries (node l p r h n)).length
      simp only [entries, List.length_append, List.length_cons, ← il ok.1, ← ir ok.2.1]
      omega
  · rw [List.Nodup, List.pairwise_map]
    exact List.Pairwise.imp (fun lt => Nat.ne_of_lt lt) ord

def visit (rev : Bool) : Tree V → List (Entry V)
  | nil => []
  | node l p r _ _ => if rev then visit rev r ++ p :: visit rev l
                     else visit rev l ++ p :: visit rev r

theorem traversal (rev : Bool) (t : Tree V) :
    visit rev t = if rev then (entries t).reverse else entries t := by
  induction t with
  | nil => simp [visit, entries]
  | node l p r h n il ir => cases rev <;> simp [visit, entries, il, ir, List.append_assoc]

def Valid (t : Tree V) := Good t ∧ Ordered (entries t)

theorem update_valid {t : Tree V} (ok : Valid t) (k : Nat) (v : V) :
    Valid (insert k v t) ∧ Valid (remove k t) := by
  refine ⟨⟨(grows k v ok.1).1, ?_⟩, ⟨(shrinks k ok.1).1, ?_⟩⟩
  · rw [insert_spec k v ok.1 ok.2]
    exact put_order k v ok.2
  · rw [remove_spec k ok.1 ok.2]
    exact List.Pairwise.sublist List.filter_sublist ok.2

-- Non-vacuity: start from an actual valid root, then use preservation.
example (k : Nat) (v : V) : Valid (insert k v nil) := by
  have empty : Valid (nil : Tree V) := by simp [Valid, Good, Ordered, entries]
  exact (update_valid empty k v).1

theorem lookup_cost (k : Nat) {t : Tree V} (ok : Good t) : comparisons k t ≤ ht t := by
  induction t with
  | nil => exact Nat.le_refl _
  | node l p r h n il ir =>
    rw [Good] at ok
    have a := il ok.1
    have b := ir ok.2.1
    simp only [comparisons, search] at a b ⊢
    rw [show ht (node l p r h n) = h from rfl]
    split <;> try split
    all_goals omega

-- Compute adjacent minimum sizes together; no external arithmetic oracle.
def mins : Nat → Nat × Nat
  | 0 => (0,1)
  | n+1 => let (a,b) := mins n; (b, a+b+1)

def minimum (n : Nat) := (mins n).1

theorem recurrence (n : Nat) : minimum (n+2) = minimum n + minimum (n+1) + 1 := by
  simp [minimum, mins]

theorem mono {m n : Nat} (h : m ≤ n) : minimum m ≤ minimum n := by
  induction h with
  | refl => exact Nat.le_refl _
  | @step n _ ih =>
    apply Nat.le_trans ih
    cases n with
    | zero => decide
    | succ k => rw [recurrence]; omega

theorem min_nodes {t : Tree V} (ok : Good t) : minimum (ht t) ≤ count t := by
  induction t with
  | nil => exact Nat.le_refl _
  | node l p r h n il ir =>
    rw [Good] at ok
    have a := il ok.1
    have b := ir ok.2.1
    change minimum h ≤ n
    match h with
    | 0 => omega
    | 1 => have : minimum 1 = 1 := rfl; omega
    | k+2 =>
      rw [recurrence]
      have x := mono (m := k) (n := ht l) (by omega)
      have y := mono (m := k) (n := ht r) (by omega)
      rcases Nat.le_total (ht l) (ht r) with le | le
      · have z := mono (m := k+1) (n := ht r) (by omega); omega
      · have z := mono (m := k+1) (n := ht l) (by omega); omega

theorem height_bound {t : Tree V} (ok : Good t) (fits : count t ≤ 4294967295) : ht t ≤ 45 := by
  have low := min_nodes ok
  have threshold : minimum 46 = 4807526975 := by decide
  by_cases h : 46 ≤ ht t
  · have := mono h; omega
  · omega

-- At balance entry the changed child may have grown once. Each rotation
-- builds at most two successive levels above its input subtrees.
theorem intermediate_height (a b : Nat) (ha : a ≤ 45 + 1) (hb : b ≤ 45 + 1) :
    max a b + 1 ≤ 255 ∧ max (max a b + 1) 46 + 1 ≤ 255 := by omega

theorem updates {t : Tree V} (ok : Valid t) (k x : Nat) (v w : V) :
    (get x (insert k v t) = some w ↔ (x = k ∧ w = v) ∨ (get x t = some w ∧ x ≠ k)) ∧
    (get x (remove k t) = some w ↔ get x t = some w ∧ x ≠ k) := by
  have valid := update_valid ok k v
  rw [lookup x w valid.1.2, lookup x w valid.2.2, lookup x w ok.2,
      insert_spec k v ok.1 ok.2, put_mem k v ok.2, remove_spec k ok.1 ok.2]
  simp [erase]

end Dict
