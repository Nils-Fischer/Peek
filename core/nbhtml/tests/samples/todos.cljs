(ns app.todos
  "A small todo list with Reagent."
  (:require [reagent.core :as r]
            [reagent.dom.client :as rdom]
            [clojure.string :as str]))

(defonce state (r/atom {:next-id 1 :items (sorted-map) :filter :all}))

(defn add-todo! [title]
  (when-not (str/blank? title)
    (swap! state (fn [{:keys [next-id] :as s}]
                   (-> s
                       (assoc-in [:items next-id] {:id next-id :title (str/trim title) :done? false})
                       (update :next-id inc))))))

(defn toggle! [id] (swap! state update-in [:items id :done?] not))

(defn visible [{:keys [items filter]}]
  (case filter
    :active (remove :done? (vals items))
    :done   (filter :done? (vals items))
    (vals items)))

(defn todo-input []
  (let [text (r/atom "")]
    (fn []
      [:input {:value @text
               :placeholder "What needs doing?"
               :on-change #(reset! text (.. % -target -value))
               :on-key-down #(when (= "Enter" (.-key %))
                               (add-todo! @text)
                               (reset! text ""))}])))

(defn app []
  [:main
   [todo-input]
   [:ul
    (for [{:keys [id title done?]} (visible @state)]
      ^{:key id}
      [:li {:class (when done? "done") :on-click #(toggle! id)} title])]
   [:p (count (remove :done? (vals (:items @state)))) " left"]])

(defonce root (rdom/create-root (js/document.getElementById "app")))
(defn ^:export init [] (rdom/render root [app]))

;; Log state transition via JS interop
(defn log-state! [label]
  (js/console.debug label #js {:count (count @todos) :pattern #"^todo-\d+$"}))
