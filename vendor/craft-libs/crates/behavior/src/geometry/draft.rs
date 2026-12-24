//! An outline being drawn by a selection or freeform tool, and how it closes: [`OutlineDraft`].
//!
//! The Lasso, the Polygonal Lasso and the Freeform Pen, Select and Mask's Polygonal Lasso, and
//! Content-Aware Fill's and Liquify's lassos share this one state machine. It takes plain input
//! (document points, the modifiers, the zoom), so a canvas tool feeds it from its pointer and key
//! calls and paints [`points`](OutlineDraft::points) itself.



