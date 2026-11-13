// F# script: summary statistics for a CSV of measurements.
#r "nuget: FSharp.Data, 6.4.0"
open System
open FSharp.Data

type Measurements = CsvProvider<"time,sensor,value\n2026-01-01T00:00:00,a,1.5">

type Summary = { Sensor: string; Count: int; Mean: float; Max: float }

let summarize (rows: Measurements.Row seq) =
    rows
    |> Seq.groupBy (fun r -> r.Sensor)
    |> Seq.map (fun (sensor, rs) ->
        let values = rs |> Seq.map (fun r -> float r.Value) |> Seq.toArray
        { Sensor = sensor
          Count = values.Length
          Mean = Array.average values
          Max = Array.max values })
    |> Seq.sortBy (fun s -> s.Sensor)

let data = Measurements.Load(fsi.CommandLineArgs |> Array.tryItem 1 |> Option.defaultValue "data.csv")

for s in summarize data.Rows do
    printfn "%-8s n=%4d mean=%8.3f max=%8.3f" s.Sensor s.Count s.Mean s.Max

match Seq.isEmpty data.Rows with
| true -> eprintfn "no rows"; exit 1
| false -> ()

(* Nested (* block *) comment *)
[<Measure>] type ms
type Result<'T> = Ok of 'T | Error of string
let compute (x: float<ms>) = $"Elapsed: {x}"
